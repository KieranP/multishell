mod action;
mod action_editing;
mod layering;
mod named_settings;
mod trust;

use serde::{Deserialize, Serialize};

use super::choices::{ServiceIntegration, WorktreeSortOrder};
use super::present_or_default;
use super::worktree::WorktreeSettings;
use crate::shared::decoding::{lossy, tolerant};

#[cfg(test)]
pub(crate) use action::samples as action_samples;
pub use action::{ActionShortcuts, ProjectAction};
pub use action_editing::{ActionTabChange, FileActions, RenamedAction};

/// The numbered colours of a theme's palette, normal 0-7 then bright 8-15,
/// which a project's icon tint names one of.
pub const ANSI_SLOT_COUNT: usize = 16;
/// A project's own "no tint", saved to stand over a repository's tint, as
/// nothing would let it show through. Read as none wherever it is drawn.
const NO_TINT: i64 = -1;
/// How many files a project remembers a trust answer for.
const REMEMBERED_DECISION_LIMIT: usize = 16;

/// Per-project preferences, a `None` override following the global; Docs/design/settings.md.
/// Keys from before a rename stay, as a new key drops every saved trust answer and choice.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "SavedProjectSettings")]
pub struct ProjectSettings {
    /// This and the next two take blank as "none", having no other spelling
    /// for it, so a blank override survives a reload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree_directory: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch_prefix: Option<String>,
    /// The branch merges are measured against. `None` detects it: `origin/HEAD`,
    /// then `origin/main`, `origin/master`, `main`, `master`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    /// Scripts run through the user's login shell around `git worktree add`
    /// and `remove`. Blank is no hook; see Docs/design/hooks.md.
    pub pre_create_hook: String,
    pub post_create_hook: String,
    pub pre_delete_hook: String,
    pub post_delete_hook: String,
    /// Paths each new worktree links back to the repository's own, one per
    /// line: `node_modules`, a build cache.
    pub linked_paths: String,
    /// Paths copied from the repository into each new worktree, one per
    /// line, for what git does not carry: `.env`, a local config.
    pub copied_paths: String,
    /// An agent id; `shared::agents::NONE_ID` opts this project out of the
    /// global's agent. Blank reads as following the global.
    #[serde(rename = "preferredAgentID", skip_serializing_if = "Option::is_none")]
    pub preferred_agent_id: Option<String>,
    /// Extra arguments the agent starts with here. `""` is the override to no
    /// flags at all; see Docs/design/agents/launch-arguments.md.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_flags: Option<String>,
    /// Whether new tabs here start the agent.
    #[serde(rename = "autoStartAgent", skip_serializing_if = "Option::is_none")]
    pub auto_starts_agent: Option<bool>,
    /// Whether the tab a worktree created here opens starts the agent.
    #[serde(
        rename = "autoStartAgentOnCreate",
        skip_serializing_if = "Option::is_none"
    )]
    pub auto_starts_agent_on_create: Option<bool>,
    /// Whether a worktree here opens a terminal when it is turned to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opens_terminal_on_select: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree_sort_order: Option<WorktreeSortOrder>,
    /// Whether this project's active worktrees are listed above the rest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shows_active_worktrees_first: Option<bool>,
    /// Whether a worktree created here opens a terminal once the create, and
    /// any post-create hook, is done.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opens_terminal_on_create: Option<bool>,
    /// Whether conflicts from updating a worktree here go to the agent
    /// unasked. A repository's file cannot say it.
    #[serde(
        rename = "sendConflictsToPreferredAgent",
        skip_serializing_if = "Option::is_none"
    )]
    pub sends_conflicts_to_preferred_agent: Option<bool>,
    /// A shell id, `login` meaning `$SHELL` here whatever it says.
    #[serde(rename = "defaultShell", skip_serializing_if = "Option::is_none")]
    pub preferred_shell_id: Option<String>,
    /// The sidebar glyph, a symbol name; kept as written, so a name this
    /// build cannot draw is a teammate's to draw.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_glyph: Option<String>,
    /// A slot in the theme's sixteen ANSI colours, or `-1`, the stored "no
    /// tint" that stands over a repository's. `None` is the chrome's own text.
    #[serde(skip_serializing_if = "Option::is_none")]
    icon_tint: Option<i64>,
    /// The integrations turned off here, in `ServiceIntegration::ALL` order
    /// without repeats; every other one is read where its tool is installed.
    disabled_integrations: Vec<ServiceIntegration>,
    /// One answer per `.multishell.json`, against the sha256 of its bytes,
    /// newest first; the key is the one the first answers were saved under.
    #[serde(rename = "sharedHooks")]
    trust_decisions: Vec<TrustDecision>,
    /// The user's own actions; layered, the file's too (Docs/design/actions.md).
    pub actions: Vec<ProjectAction>,
    /// Keys for any action the Actions page lists, the file's included.
    pub action_shortcuts: ActionShortcuts,
}

/// The user's answer to "trust what this repository's `.multishell.json`
/// asks for?", against the sha256 of the file's bytes; see settings.md.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TrustDecision {
    pub digest: String,
    #[serde(rename = "trusted")]
    pub is_trusted: bool,
}

impl ProjectSettings {
    pub fn icon_tint(&self) -> Option<i64> {
        self.icon_tint
    }

    /// A slot the theme lacks is no tint; `-1` stands over a repository's.
    pub fn set_icon_tint(&mut self, slot: Option<i64>) {
        self.icon_tint = own_tint(slot);
    }

    /// The project's value where it has one, the global otherwise, either
    /// trimmed.
    pub fn effective_worktree_settings(&self, defaults: &WorktreeSettings) -> WorktreeSettings {
        WorktreeSettings {
            worktree_directory: self
                .worktree_directory
                .clone()
                .unwrap_or_else(|| defaults.worktree_directory.clone()),
            branch_prefix: self
                .branch_prefix
                .clone()
                .unwrap_or_else(|| defaults.branch_prefix.clone()),
        }
        .trimmed()
    }

    pub fn disabled_integrations(&self) -> &[ServiceIntegration] {
        &self.disabled_integrations
    }

    pub fn enables(&self, integration: ServiceIntegration) -> bool {
        !self.disabled_integrations.contains(&integration)
    }

    /// Kept in `ServiceIntegration::ALL` order without repeats, so turning
    /// one off and on again leaves the state file as it was.
    pub fn set_integration(&mut self, integration: ServiceIntegration, is_enabled: bool) {
        let mut disabled = std::mem::take(&mut self.disabled_integrations);
        disabled.retain(|it| *it != integration);
        if !is_enabled {
            disabled.push(integration);
        }
        self.set_disabled_integrations(disabled);
    }

    /// The same form for a list written whole, as the command line does.
    pub fn set_disabled_integrations(&mut self, disabled: Vec<ServiceIntegration>) {
        self.disabled_integrations = ServiceIntegration::ALL
            .into_iter()
            .filter(|it| disabled.contains(it))
            .collect();
    }

    pub fn trust_decisions(&self) -> &[TrustDecision] {
        &self.trust_decisions
    }

    /// Stores the answer for `digest`, replacing any earlier one about those
    /// bytes and moving it to the front, so the longest unasked-about falls off.
    pub fn record_trust_decision(&mut self, digest: &str, is_trusted: bool) {
        self.trust_decisions.retain(|it| it.digest != digest);
        self.trust_decisions.insert(
            0,
            TrustDecision {
                digest: digest.to_owned(),
                is_trusted,
            },
        );
        self.trust_decisions.truncate(REMEMBERED_DECISION_LIMIT);
    }
}

/// A slot the theme has, or the stored "no tint".
fn own_tint(slot: Option<i64>) -> Option<i64> {
    slot.filter(|it| *it == NO_TINT || usize::try_from(*it).is_ok_and(|it| it < ANSI_SLOT_COUNT))
}

/// The state file's shape and verbs: a wrong type fails the file where the app wrote it;
/// what a newer build or a hand edit may write is tolerated, a list losing bad entries.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedProjectSettings {
    worktree_directory: Option<String>,
    branch_prefix: Option<String>,
    default_branch: Option<String>,
    #[serde(default, deserialize_with = "present_or_default")]
    pre_create_hook: String,
    #[serde(default, deserialize_with = "present_or_default")]
    post_create_hook: String,
    #[serde(default, deserialize_with = "present_or_default")]
    pre_delete_hook: String,
    #[serde(default, deserialize_with = "present_or_default")]
    post_delete_hook: String,
    #[serde(default, deserialize_with = "present_or_default")]
    linked_paths: String,
    #[serde(default, deserialize_with = "present_or_default")]
    copied_paths: String,
    #[serde(rename = "preferredAgentID")]
    preferred_agent_id: Option<String>,
    agent_flags: Option<String>,
    #[serde(rename = "autoStartAgent")]
    auto_starts_agent: Option<bool>,
    /// Absent follows the global, not `autoStartAgent`: seeding it from the
    /// other turns the global into an override on every load.
    #[serde(rename = "autoStartAgentOnCreate")]
    auto_starts_agent_on_create: Option<bool>,
    opens_terminal_on_select: Option<bool>,
    #[serde(default, deserialize_with = "tolerant")]
    worktree_sort_order: Option<WorktreeSortOrder>,
    shows_active_worktrees_first: Option<bool>,
    opens_terminal_on_create: Option<bool>,
    #[serde(rename = "sendConflictsToPreferredAgent")]
    sends_conflicts_to_preferred_agent: Option<bool>,
    #[serde(rename = "defaultShell")]
    preferred_shell_id: Option<String>,
    icon_glyph: Option<String>,
    #[serde(default, deserialize_with = "tolerant")]
    icon_tint: Option<i64>,
    #[serde(default, deserialize_with = "lossy")]
    disabled_integrations: Vec<ServiceIntegration>,
    /// An answer that will not read costs that answer, and its file is asked about again;
    /// one an older build stored against the hook text has no digest, so is never trusted.
    #[serde(rename = "sharedHooks", default, deserialize_with = "lossy")]
    trust_decisions: Vec<TrustDecision>,
    #[serde(default, deserialize_with = "lossy")]
    actions: Vec<ProjectAction>,
    #[serde(default, deserialize_with = "tolerant")]
    action_shortcuts: ActionShortcuts,
}

impl From<SavedProjectSettings> for ProjectSettings {
    fn from(saved: SavedProjectSettings) -> ProjectSettings {
        // Blank is noise for the fields with a spelling of their own for
        // none; agent flags keep it, `""` being their only way to say none.
        let non_empty = |text: Option<String>| text.filter(|it| !it.is_empty());
        ProjectSettings {
            worktree_directory: saved.worktree_directory,
            branch_prefix: saved.branch_prefix,
            default_branch: saved.default_branch,
            pre_create_hook: saved.pre_create_hook,
            post_create_hook: saved.post_create_hook,
            pre_delete_hook: saved.pre_delete_hook,
            post_delete_hook: saved.post_delete_hook,
            linked_paths: saved.linked_paths,
            copied_paths: saved.copied_paths,
            preferred_agent_id: non_empty(saved.preferred_agent_id),
            agent_flags: saved.agent_flags,
            auto_starts_agent: saved.auto_starts_agent,
            auto_starts_agent_on_create: saved.auto_starts_agent_on_create,
            opens_terminal_on_select: saved.opens_terminal_on_select,
            worktree_sort_order: saved.worktree_sort_order,
            shows_active_worktrees_first: saved.shows_active_worktrees_first,
            opens_terminal_on_create: saved.opens_terminal_on_create,
            sends_conflicts_to_preferred_agent: saved.sends_conflicts_to_preferred_agent,
            preferred_shell_id: non_empty(saved.preferred_shell_id),
            icon_glyph: non_empty(saved.icon_glyph),
            icon_tint: own_tint(saved.icon_tint),
            disabled_integrations: saved.disabled_integrations,
            trust_decisions: saved.trust_decisions,
            actions: ProjectAction::uniquely_named(saved.actions),
            action_shortcuts: saved.action_shortcuts,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::action::samples::{migrate, serve};
    use super::*;
    use crate::shared::json::file_bytes;

    fn read(json: &str) -> ProjectSettings {
        serde_json::from_str(json).unwrap()
    }

    fn round_trip(settings: &ProjectSettings) -> ProjectSettings {
        serde_json::from_slice(&file_bytes(settings).unwrap()).unwrap()
    }

    fn global_defaults() -> WorktreeSettings {
        WorktreeSettings {
            worktree_directory: "/global/trees".to_owned(),
            branch_prefix: "team/".to_owned(),
        }
    }

    #[test]
    fn every_stored_field_is_written_under_the_key_the_state_file_has() {
        let mut every_field = ProjectSettings {
            worktree_directory: Some("trees".to_owned()),
            branch_prefix: Some("k/".to_owned()),
            default_branch: Some("main".to_owned()),
            pre_create_hook: "a".to_owned(),
            post_create_hook: "b".to_owned(),
            pre_delete_hook: "c".to_owned(),
            post_delete_hook: "d".to_owned(),
            linked_paths: "node_modules".to_owned(),
            copied_paths: ".env".to_owned(),
            preferred_agent_id: Some("codex".to_owned()),
            agent_flags: Some("--yolo".to_owned()),
            auto_starts_agent: Some(true),
            auto_starts_agent_on_create: Some(true),
            opens_terminal_on_select: Some(true),
            opens_terminal_on_create: Some(true),
            sends_conflicts_to_preferred_agent: Some(true),
            worktree_sort_order: Some(WorktreeSortOrder::Alphabetical),
            shows_active_worktrees_first: Some(true),
            preferred_shell_id: Some("/bin/zsh".to_owned()),
            icon_glyph: Some("star".to_owned()),
            actions: vec![serve()],
            ..ProjectSettings::default()
        };
        every_field.set_icon_tint(Some(2));
        every_field.set_integration(ServiceIntegration::GitHub, false);
        every_field.record_trust_decision("beef", true);
        let written = serde_json::to_value(&every_field).unwrap();
        let mut keys: Vec<&str> = written
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "actionShortcuts",
                "actions",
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
                "sharedHooks",
                "showsActiveWorktreesFirst",
                "worktreeDirectory",
                "worktreeSortOrder",
            ]
        );
        assert_eq!(round_trip(&every_field), every_field);
    }

    #[test]
    fn an_empty_project_writes_only_the_fields_that_have_no_global_to_follow() {
        let written = String::from_utf8(file_bytes(&ProjectSettings::default()).unwrap()).unwrap();
        assert_eq!(
            written,
            "{\n  \"actionShortcuts\" : {\n\n  },\n  \"actions\" : [\n\n  ],\n  \"copiedPaths\" : \"\",\n  \
             \"disabledIntegrations\" : [\n\n  ],\n  \"linkedPaths\" : \"\",\n  \"postCreateHook\" : \"\",\n  \
             \"postDeleteHook\" : \"\",\n  \"preCreateHook\" : \"\",\n  \"preDeleteHook\" : \"\",\n  \
             \"sharedHooks\" : [\n\n  ]\n}"
        );
    }

    #[test]
    fn an_unknown_agent_id_is_kept_and_absent_follows_the_global() {
        assert_eq!(
            read(r#"{ "preferredAgentID": "future-agent" }"#)
                .preferred_agent_id
                .as_deref(),
            Some("future-agent")
        );
        let empty = read("{}");
        assert_eq!(empty.preferred_agent_id, None);
        assert_eq!(empty.auto_starts_agent, None);
        assert_eq!(
            read(r#"{ "autoStartAgent": false }"#).auto_starts_agent,
            Some(false)
        );
    }

    #[test]
    fn auto_start_and_open_on_create_follow_the_global_until_overridden() {
        let empty = read("{}");
        assert_eq!(empty.auto_starts_agent_on_create, None);
        assert_eq!(empty.opens_terminal_on_create, None);
        assert_eq!(empty.opens_terminal_on_select, None);
        assert_eq!(
            read(r#"{ "autoStartAgent": true }"#).auto_starts_agent_on_create,
            None
        );
        assert_eq!(
            read(r#"{ "autoStartAgent": true, "autoStartAgentOnCreate": false }"#)
                .auto_starts_agent_on_create,
            Some(false)
        );
        assert_eq!(
            read(r#"{ "opensTerminalOnCreate": false }"#).opens_terminal_on_create,
            Some(false)
        );
        assert_eq!(
            read(r#"{ "opensTerminalOnSelect": false }"#).opens_terminal_on_select,
            Some(false)
        );
    }

    #[test]
    fn an_overridden_setting_beside_one_following_the_global_survives_a_round_trip() {
        let settings = ProjectSettings {
            auto_starts_agent: Some(true),
            opens_terminal_on_create: Some(false),
            ..ProjectSettings::default()
        };
        let back = round_trip(&settings);
        assert_eq!(back.auto_starts_agent, Some(true));
        assert_eq!(back.auto_starts_agent_on_create, None);
        assert_eq!(back.opens_terminal_on_create, Some(false));
    }

    #[test]
    fn a_file_without_the_newer_fields_gets_their_defaults() {
        let settings = read(r#"{ "postCreateHook": "npm install" }"#);
        assert_eq!(settings.pre_create_hook, "");
        assert_eq!(settings.pre_delete_hook, "");
        assert_eq!(settings.linked_paths, "");
        assert_eq!(settings.copied_paths, "");
        assert_eq!(settings.post_create_hook, "npm install");
        assert_eq!(settings.preferred_shell_id, None);
        assert_eq!((settings.icon_glyph, settings.icon_tint), (None, None));
        assert_eq!(settings.default_branch, None);
        assert_eq!(settings.agent_flags, None);
    }

    #[test]
    fn a_hook_of_the_wrong_type_fails_and_null_reads_as_none() {
        assert!(serde_json::from_str::<ProjectSettings>(r#"{ "postCreateHook": 3 }"#).is_err());
        assert!(serde_json::from_str::<ProjectSettings>(r#"{ "branchPrefix": 3 }"#).is_err());
        assert_eq!(read(r#"{ "postCreateHook": null }"#).post_create_hook, "");
    }

    #[test]
    fn login_names_the_login_shell() {
        assert_eq!(
            read(r#"{ "defaultShell": "login" }"#)
                .preferred_shell_id
                .as_deref(),
            Some("login")
        );
    }

    #[test]
    fn blank_agent_flags_are_kept_and_absent_ones_follow_the_global() {
        assert_eq!(
            read(r#"{ "agentFlags": "" }"#).agent_flags.as_deref(),
            Some("")
        );
    }

    #[test]
    fn a_blank_pin_survives_a_round_trip_apart_from_an_absent_key() {
        let pinned = ProjectSettings {
            branch_prefix: Some(String::new()),
            ..ProjectSettings::default()
        };
        let restored = round_trip(&pinned);
        assert_eq!(restored.branch_prefix.as_deref(), Some(""));
        assert_eq!(restored.worktree_directory, None);
    }

    #[test]
    fn a_blank_worktree_field_reads_as_the_override_to_none() {
        let settings = read(
            r#"{ "worktreeDirectory": "", "branchPrefix": "", "defaultBranch": "", "postCreateHook": "" }"#,
        );
        assert_eq!(settings.branch_prefix.as_deref(), Some(""));
        assert_eq!(settings.worktree_directory.as_deref(), Some(""));
        assert_eq!(settings.default_branch.as_deref(), Some(""));
        assert_eq!(
            settings
                .effective_worktree_settings(&global_defaults())
                .branch_prefix,
            ""
        );
        assert_eq!(
            read(r#"{ "defaultBranch": "develop" }"#)
                .default_branch
                .as_deref(),
            Some("develop")
        );
    }

    #[test]
    fn a_blank_field_with_a_sentinel_of_its_own_stays_no_override() {
        let settings = read(r#"{ "preferredAgentID": "", "defaultShell": "", "iconGlyph": "" }"#);
        assert_eq!(settings.preferred_agent_id, None);
        assert_eq!(settings.preferred_shell_id, None);
        assert_eq!(settings.icon_glyph, None);
    }

    #[test]
    fn a_projects_unknown_sort_order_follows_the_global() {
        assert_eq!(
            read(r#"{ "worktreeSortOrder": "byMergeState" }"#).worktree_sort_order,
            None
        );
    }

    #[test]
    fn an_icon_tint_outside_the_theme_or_of_the_wrong_type_is_dropped() {
        let tint = |json: &str| read(json).icon_tint();
        assert_eq!(tint(r#"{ "iconTint": 16 }"#), None);
        assert_eq!(tint(r#"{ "iconTint": -2 }"#), None);
        assert_eq!(tint(r#"{ "iconTint": -1 }"#), Some(NO_TINT));
        assert_eq!(tint(r#"{ "iconTint": "red" }"#), None);
        assert_eq!(tint(r#"{ "iconTint": 3 }"#), Some(3));
        assert_eq!(
            read(r#"{ "iconGlyph": "🚀", "iconTint": 3 }"#)
                .icon_glyph
                .as_deref(),
            Some("🚀")
        );
    }

    #[test]
    fn the_listing_fields_follow_the_global_until_chosen() {
        let empty = read("{}");
        assert_eq!(empty.worktree_sort_order, None);
        assert_eq!(empty.shows_active_worktrees_first, None);
        let chosen = read(
            r#"{ "worktreeSortOrder": "createdOldestFirst", "showsActiveWorktreesFirst": false }"#,
        );
        assert_eq!(
            chosen.worktree_sort_order,
            Some(WorktreeSortOrder::CreatedOldestFirst)
        );
        assert_eq!(chosen.shows_active_worktrees_first, Some(false));
    }

    #[test]
    fn a_projects_old_removal_flag_is_ignored_now_that_the_setting_is_global() {
        assert_eq!(
            read(r#"{ "confirmsWorktreeRemoval": false }"#),
            ProjectSettings::default()
        );
    }

    #[test]
    fn a_project_without_a_decision_has_none_and_a_broken_one_costs_only_itself() {
        assert!(read("{}").trust_decisions().is_empty());
        let decided = read(r#"{ "sharedHooks": [{ "digest": "abc", "trusted": true }] }"#);
        assert_eq!(
            decided.trust_decisions(),
            [TrustDecision {
                digest: "abc".to_owned(),
                is_trusted: true
            }]
        );
        let broken = read(r#"{ "sharedHooks": "yes", "branchPrefix": "k/" }"#);
        assert!(broken.trust_decisions().is_empty());
        assert_eq!(broken.branch_prefix.as_deref(), Some("k/"));
        let one_broken = read(
            r#"{ "sharedHooks": [{ "digest": "abc" }, { "digest": "beef", "trusted": false }], "branchPrefix": "k/" }"#,
        );
        assert_eq!(
            one_broken.trust_decisions(),
            [TrustDecision {
                digest: "beef".to_owned(),
                is_trusted: false
            }]
        );
        assert_eq!(one_broken.branch_prefix.as_deref(), Some("k/"));
    }

    #[test]
    fn a_written_decision_comes_back_under_shared_hooks() {
        let mut two = ProjectSettings::default();
        two.record_trust_decision("beef", false);
        two.record_trust_decision("abc", true);
        let written = serde_json::to_value(&two).unwrap();
        assert_eq!(
            written["sharedHooks"],
            json!([{ "digest": "abc", "trusted": true }, { "digest": "beef", "trusted": false }])
        );
        assert_eq!(round_trip(&two).trust_decisions(), two.trust_decisions());
    }

    #[test]
    fn a_decision_stored_against_the_hook_text_is_dropped_rather_than_trusted() {
        let legacy = read(
            r#"{ "sharedHooks": { "hooks": "post-create:\nnpm ci", "trusted": true }, "branchPrefix": "k/" }"#,
        );
        assert!(legacy.trust_decisions().is_empty());
        assert_eq!(legacy.branch_prefix.as_deref(), Some("k/"));
    }

    #[test]
    fn a_new_answer_goes_first_replaces_one_about_the_same_bytes_and_the_oldest_falls_off() {
        let mut settings = ProjectSettings::default();
        for index in 0..=REMEMBERED_DECISION_LIMIT {
            settings.record_trust_decision(&format!("d{index}"), true);
        }
        settings.record_trust_decision("d5", false);
        let digests: Vec<&str> = settings
            .trust_decisions()
            .iter()
            .map(|it| it.digest.as_str())
            .collect();
        assert_eq!(digests.len(), REMEMBERED_DECISION_LIMIT);
        assert_eq!(digests[0], "d5");
        assert!(!settings.trust_decisions()[0].is_trusted);
        assert!(!digests.contains(&"d0"));
        assert_eq!(digests.iter().filter(|it| **it == "d5").count(), 1);
    }

    #[test]
    fn every_integration_is_on_until_turned_off() {
        let mut settings = ProjectSettings::default();
        assert!(
            ServiceIntegration::ALL
                .iter()
                .all(|it| settings.enables(*it))
        );
        settings.set_integration(ServiceIntegration::GitHub, false);
        assert!(!settings.enables(ServiceIntegration::GitHub));
        assert!(settings.enables(ServiceIntegration::CircleCi));
    }

    #[test]
    fn turning_integrations_off_in_any_order_writes_one_list() {
        let mut first = ProjectSettings::default();
        first.set_integration(ServiceIntegration::GitHub, false);
        first.set_integration(ServiceIntegration::CircleCi, false);
        first.set_integration(ServiceIntegration::GitHub, false);
        let mut second = ProjectSettings::default();
        second.set_integration(ServiceIntegration::CircleCi, false);
        second.set_integration(ServiceIntegration::GitHub, false);
        assert_eq!(
            first.disabled_integrations(),
            [ServiceIntegration::CircleCi, ServiceIntegration::GitHub]
        );
        assert_eq!(first, second);
    }

    #[test]
    fn turning_an_integration_back_on_leaves_the_settings_as_they_were() {
        let mut settings = ProjectSettings::default();
        settings.set_integration(ServiceIntegration::CircleCi, false);
        settings.set_integration(ServiceIntegration::CircleCi, true);
        assert_eq!(settings, ProjectSettings::default());
    }

    #[test]
    fn an_integration_a_newer_build_named_costs_that_entry_alone() {
        assert_eq!(
            read(r#"{ "disabledIntegrations": ["gitlab", "github", 7] }"#).disabled_integrations(),
            [ServiceIntegration::GitHub]
        );
        assert!(read("{}").disabled_integrations().is_empty());
    }

    #[test]
    fn the_users_own_actions_survive_a_reload_and_a_repeated_name_keeps_its_first() {
        let settings = ProjectSettings {
            actions: vec![serve(), migrate()],
            ..ProjectSettings::default()
        };
        assert_eq!(round_trip(&settings).actions, [serve(), migrate()]);
        let repeated = read(
            r#"{ "actions": [{ "name": "A", "command": "one" }, { "name": " ", "command": "x" }, { "name": "A", "command": "two" }] }"#,
        );
        assert_eq!(repeated.actions, [ProjectAction::new("A", "one")]);
        assert!(
            read(r#"{ "actionShortcuts": 3 }"#)
                .action_shortcuts
                .is_empty()
        );
    }

    #[test]
    fn nil_fields_fall_back_to_the_global_defaults() {
        assert_eq!(
            ProjectSettings::default().effective_worktree_settings(&global_defaults()),
            global_defaults()
        );
    }

    #[test]
    fn each_worktree_field_overrides_independently() {
        let prefixed = ProjectSettings {
            branch_prefix: Some("kieran/".to_owned()),
            ..ProjectSettings::default()
        }
        .effective_worktree_settings(&global_defaults());
        assert_eq!(prefixed.worktree_directory, "/global/trees");
        assert_eq!(prefixed.branch_prefix, "kieran/");
        let moved = ProjectSettings {
            worktree_directory: Some("../mine".to_owned()),
            ..ProjectSettings::default()
        }
        .effective_worktree_settings(&global_defaults());
        assert_eq!(moved.worktree_directory, "../mine");
        assert_eq!(moved.branch_prefix, "team/");
    }

    #[test]
    fn a_global_prefix_with_a_trailing_space_names_a_branch_without_it() {
        let effective = ProjectSettings::default().effective_worktree_settings(&WorktreeSettings {
            worktree_directory: " ../trees ".to_owned(),
            branch_prefix: "feat/ ".to_owned(),
        });
        assert_eq!(effective.qualified_branch("tabs"), "feat/tabs");
        assert_eq!(effective.worktree_directory, "../trees");
    }

    #[test]
    fn a_whitespace_override_means_none() {
        let effective = ProjectSettings {
            branch_prefix: Some(" ".to_owned()),
            ..ProjectSettings::default()
        }
        .effective_worktree_settings(&global_defaults());
        assert_eq!(effective.branch_prefix, "");
        assert_eq!(effective.qualified_branch("tabs"), "tabs");
    }

    #[test]
    fn a_whitespace_directory_override_means_the_default_container() {
        let effective = ProjectSettings {
            worktree_directory: Some(" ".to_owned()),
            ..ProjectSettings::default()
        }
        .effective_worktree_settings(&global_defaults());
        assert_eq!(
            effective.worktree_container(
                "multishell",
                std::path::Path::new("/Users/dev/Work/multishell"),
                None
            ),
            std::path::Path::new("/Users/dev/Work/multishell-worktrees")
        );
    }

    #[test]
    fn a_field_this_build_has_not_got_is_dropped_on_the_next_write() {
        let written: Value =
            serde_json::to_value(read(r#"{ "someFutureField": 1, "branchPrefix": "k/" }"#))
                .unwrap();
        assert_eq!(written.get("someFutureField"), None);
        assert_eq!(written["branchPrefix"], "k/");
    }
}
