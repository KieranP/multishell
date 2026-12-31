//! A project's own settings over its repository's file; see
//! docs/design/settings/values-and-trust.md.

use super::{ProjectAction, ProjectSettings};
use crate::model::settings::icon_tint::IconTint;
use crate::model::settings::{SharedProjectSettings, WorktreeSortOrder};
use crate::trimming::trimmed_of_all_whitespace_or_none;

const FOLDER_GLYPH: &str = "folder";

/// What a project's rows draw by in every list, borrowed: `layered` clones
/// each hook and action, which a list drawn many times a second cannot pay for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowSettings<'a> {
    pub icon_glyph: Option<&'a str>,
    /// The palette's slot; `None` is the chrome's own text.
    pub icon_tint: Option<usize>,
    pub worktree_sort_order: Option<WorktreeSortOrder>,
    pub shows_active_worktrees_first: Option<bool>,
}

impl ProjectSettings {
    /// Those of `layered`. The file's need no yes, as they only draw.
    pub fn row_settings<'a>(
        &'a self,
        shared: Option<&'a SharedProjectSettings>,
    ) -> RowSettings<'a> {
        RowSettings {
            icon_glyph: symbol_name(self.icon_glyph.as_deref())
                .or_else(|| symbol_name(shared?.icon_glyph.as_deref())),
            // The user's own "no tint" stands over the file's, drawn as none.
            icon_tint: self
                .icon_tint
                .or_else(|| shared?.icon_tint)
                .and_then(IconTint::slot),
            worktree_sort_order: self
                .worktree_sort_order
                .or_else(|| shared?.worktree_sort_order),
            shows_active_worktrees_first: self
                .shows_active_worktrees_first
                .or_else(|| shared?.shows_active_worktrees_first),
        }
    }

    /// The settings in force: the file fills only the gaps the user left, and
    /// what a yes covers only once it is given. Never to be saved as the user's.
    pub fn layered(&self, shared: Option<&SharedProjectSettings>) -> ProjectSettings {
        let row = self.row_settings(shared);
        let own = ProjectSettings {
            icon_glyph: row.icon_glyph.map(str::to_owned),
            icon_tint: row.icon_tint.and_then(IconTint::of_slot),
            worktree_sort_order: row.worktree_sort_order,
            shows_active_worktrees_first: row.shows_active_worktrees_first,
            ..self.clone()
        };
        let Some(shared) = shared.map(|it| self.shared_settings_in_force(it)) else {
            return own;
        };
        let script = |own: String, file: Option<String>| match own.is_empty() {
            true => file.unwrap_or_default(),
            false => own,
        };
        ProjectSettings {
            worktree_directory: own.worktree_directory.or(shared.worktree_directory),
            branch_prefix: own.branch_prefix.or(shared.branch_prefix),
            default_branch: own.default_branch.or(shared.default_branch),
            pre_create_hook: script(own.pre_create_hook, shared.pre_create_hook),
            post_create_hook: script(own.post_create_hook, shared.post_create_hook),
            pre_delete_hook: script(own.pre_delete_hook, shared.pre_delete_hook),
            post_delete_hook: script(own.post_delete_hook, shared.post_delete_hook),
            linked_paths: script(own.linked_paths, shared.linked_paths),
            copied_paths: script(own.copied_paths, shared.copied_paths),
            auto_starts_agent: own.auto_starts_agent.or(shared.auto_starts_agent),
            auto_starts_agent_on_create: own
                .auto_starts_agent_on_create
                .or(shared.auto_starts_agent_on_create),
            opens_terminal_on_select: own
                .opens_terminal_on_select
                .or(shared.opens_terminal_on_select),
            opens_terminal_on_create: own
                .opens_terminal_on_create
                .or(shared.opens_terminal_on_create),
            actions: layered_actions(own.actions, shared.actions.unwrap_or_default()),
            ..own
        }
    }

    /// Whether the glyph or tint `layered` draws is the file's.
    pub fn takes_icon_from(&self, shared: &SharedProjectSettings) -> bool {
        let takes_glyph = symbol_name(self.icon_glyph.as_deref()).is_none()
            && symbol_name(shared.icon_glyph.as_deref()).is_some();
        let takes_tint = self.icon_tint.is_none() && shared.drawn_tint().is_some();
        takes_glyph || takes_tint
    }

    /// The folder is stored as nothing, unless the file's glyph would show
    /// through nothing, where it is stored by name to stand over it.
    pub fn pick_icon_glyph(&mut self, glyph: Option<&str>, file: Option<&SharedProjectSettings>) {
        let is_covering = symbol_name(file.and_then(|it| it.icon_glyph.as_deref())).is_some();
        self.icon_glyph = match glyph.filter(|it| *it != FOLDER_GLYPH) {
            Some(glyph) => Some(glyph.to_owned()),
            None => is_covering.then(|| FOLDER_GLYPH.to_owned()),
        };
    }

    /// No tint is stored as nothing, unless the file's would show through.
    pub fn pick_icon_tint(&mut self, slot: Option<usize>, file: Option<&SharedProjectSettings>) {
        let is_covering = file.is_some_and(|it| it.drawn_tint().is_some());
        self.icon_tint = match slot {
            Some(slot) => IconTint::of_slot(slot),
            None => is_covering.then_some(IconTint::NoTint),
        };
    }
}

/// A row the Actions page has not filled in stands in for nothing.
fn layered_actions(own: Vec<ProjectAction>, file: Vec<ProjectAction>) -> Vec<ProjectAction> {
    let filled_in = own.into_iter().filter(ProjectAction::is_filled_in);
    ProjectAction::uniquely_named(filled_in.chain(file).collect())
}

/// A name this build cannot draw is still a name, a teammate's build drawing
/// it; an emoji, which an older build offered, is a gap.
fn symbol_name(glyph: Option<&str>) -> Option<&str> {
    trimmed_of_all_whitespace_or_none(glyph?).filter(|it| it.is_ascii())
}

#[cfg(test)]
mod tests {
    use super::super::super::shared_project_settings::samples::read;
    use super::super::action::samples::{migrate, serve};
    use super::*;

    fn trusting(shared: &SharedProjectSettings, own: ProjectSettings) -> ProjectSettings {
        let mut settings = own;
        settings.record_trust_decision(shared.digest().unwrap(), true);
        settings
    }

    const BLUE: Option<IconTint> = Some(IconTint::Slot(4));

    fn icon(glyph: Option<&str>, tint: Option<IconTint>) -> ProjectSettings {
        ProjectSettings {
            icon_glyph: glyph.map(str::to_owned),
            icon_tint: tint,
            ..ProjectSettings::default()
        }
    }

    fn shared_icon(glyph: Option<&str>, tint: Option<IconTint>) -> SharedProjectSettings {
        let mut shared = SharedProjectSettings::default();
        shared.icon_glyph = glyph.map(str::to_owned);
        shared.icon_tint = tint;
        shared
    }

    const EVERY_COVERED_KEY: &str = r#"{
        "worktreeDirectory": "trees", "preCreateHook": "a", "postCreateHook": "b",
        "preDeleteHook": "c", "postDeleteHook": "d", "linkedPaths": "node_modules",
        "copiedPaths": ".env", "autoStartAgent": true, "autoStartAgentOnCreate": true,
        "opensTerminalOnSelect": true, "opensTerminalOnCreate": true,
        "actions": [{ "name": "Start Server", "command": "npm run dev" }]
    }"#;

    #[test]
    fn a_file_not_trusted_changes_nothing_that_runs_or_reaches_the_disk() {
        let shared = read(EVERY_COVERED_KEY);
        let mut declined = ProjectSettings::default();
        declined.record_trust_decision(shared.digest().unwrap(), false);

        assert_eq!(
            ProjectSettings::default().layered(Some(&shared)),
            ProjectSettings::default()
        );
        assert_eq!(declined.layered(Some(&shared)), declined);
    }

    #[test]
    fn a_trusted_file_fills_every_gap_the_user_left() {
        let shared = read(EVERY_COVERED_KEY);

        let layered = trusting(&shared, ProjectSettings::default()).layered(Some(&shared));

        assert_eq!(layered.worktree_directory.as_deref(), Some("trees"));
        assert_eq!(
            [
                &layered.pre_create_hook,
                &layered.post_create_hook,
                &layered.pre_delete_hook,
                &layered.post_delete_hook,
                &layered.linked_paths,
                &layered.copied_paths,
            ],
            ["a", "b", "c", "d", "node_modules", ".env"]
        );
        assert_eq!(
            [
                layered.auto_starts_agent,
                layered.auto_starts_agent_on_create,
                layered.opens_terminal_on_select,
                layered.opens_terminal_on_create,
            ],
            [Some(true); 4]
        );
        assert_eq!(layered.actions, [serve()]);
    }

    #[test]
    fn the_users_own_value_stands_over_a_trusted_files() {
        let shared = read(
            r#"{ "worktreeDirectory": "trees", "branchPrefix": "team/", "defaultBranch": "develop",
                 "postCreateHook": "npm ci", "copiedPaths": ".env", "autoStartAgent": true,
                 "autoStartAgentOnCreate": true, "opensTerminalOnCreate": true,
                 "opensTerminalOnSelect": false, "worktreeSortOrder": "committedNewestFirst",
                 "showsActiveWorktreesFirst": true, "iconTint": 4 }"#,
        );
        let mut own = ProjectSettings {
            worktree_directory: Some(String::new()),
            branch_prefix: Some("me/".to_owned()),
            default_branch: Some("trunk".to_owned()),
            post_create_hook: "make".to_owned(),
            copied_paths: ".env.local".to_owned(),
            auto_starts_agent: Some(false),
            auto_starts_agent_on_create: Some(false),
            opens_terminal_on_create: Some(false),
            opens_terminal_on_select: Some(true),
            worktree_sort_order: Some(WorktreeSortOrder::Alphabetical),
            shows_active_worktrees_first: Some(false),
            ..ProjectSettings::default()
        };
        own.icon_tint = IconTint::of_slot(1);
        let own = trusting(&shared, own);

        assert_eq!(own.layered(Some(&shared)), own);
    }

    #[test]
    fn what_only_draws_needs_no_yes() {
        let shared = read(
            r#"{ "branchPrefix": "team/", "defaultBranch": "develop", "iconGlyph": "hammer",
                 "iconTint": 4, "worktreeSortOrder": "committedNewestFirst",
                 "showsActiveWorktreesFirst": true, "opensTerminalOnSelect": false,
                 "postCreateHook": "npm ci" }"#,
        );

        let layered = ProjectSettings::default().layered(Some(&shared));

        assert_eq!(layered.branch_prefix.as_deref(), Some("team/"));
        assert_eq!(layered.default_branch.as_deref(), Some("develop"));
        assert_eq!(layered.icon_glyph.as_deref(), Some("hammer"));
        assert_eq!(layered.icon_tint(), Some(4));
        assert_eq!(
            layered.worktree_sort_order,
            Some(WorktreeSortOrder::CommittedNewestFirst)
        );
        assert_eq!(layered.shows_active_worktrees_first, Some(true));
        assert_eq!(layered.opens_terminal_on_select, Some(false));
        assert_eq!(layered.post_create_hook, "");
    }

    #[test]
    fn a_whitespace_only_hook_of_the_users_turns_the_files_off() {
        let shared = read(r#"{ "postCreateHook": "npm ci" }"#);
        let own = ProjectSettings {
            post_create_hook: " ".to_owned(),
            ..ProjectSettings::default()
        };

        let layered = trusting(&shared, own).layered(Some(&shared));

        assert_eq!(layered.post_create_hook, " ");
    }

    #[test]
    fn the_users_actions_come_first_and_stand_in_for_a_file_action_of_the_same_name() {
        let shared = read(
            r#"{ "actions": [{ "name": "Start Server", "command": "npm run dev" },
                             { "name": "Run Migrations", "command": "bin/rails db:migrate" }] }"#,
        );
        let own = ProjectSettings {
            actions: vec![
                ProjectAction::new("Seed", "bin/seed"),
                ProjectAction::new("Start Server", "bin/dev"),
                ProjectAction::new("Run Migrations", ""),
            ],
            ..ProjectSettings::default()
        };

        assert_eq!(
            trusting(&shared, own).layered(Some(&shared)).actions,
            [
                ProjectAction::new("Seed", "bin/seed"),
                ProjectAction::new("Start Server", "bin/dev"),
                migrate(),
            ]
        );
    }

    #[test]
    fn a_glyph_that_is_no_symbol_name_is_a_gap_with_or_without_a_file() {
        let drawn = |own: Option<&str>, shared: Option<SharedProjectSettings>| {
            icon(own, None).layered(shared.as_ref()).icon_glyph
        };

        assert_eq!(drawn(Some("🚀"), None), None);
        assert_eq!(
            drawn(Some("🚀"), Some(shared_icon(Some("star"), None))).as_deref(),
            Some("star")
        );
        assert_eq!(drawn(None, Some(shared_icon(Some("🚀"), None))), None);
        assert_eq!(
            drawn(Some("  cylinder "), Some(shared_icon(Some("star"), None))).as_deref(),
            Some("cylinder")
        );
    }

    #[test]
    fn the_users_no_tint_stands_over_the_files_and_is_drawn_as_none() {
        let shared = shared_icon(None, BLUE);
        let untinted = icon(None, Some(IconTint::NoTint));

        assert_eq!(untinted.layered(Some(&shared)).icon_tint(), None);
        assert_eq!(untinted.layered(None).icon_tint(), None);
        assert!(!untinted.takes_icon_from(&shared));
    }

    #[test]
    fn taking_the_files_icon_agrees_with_what_is_drawn_in_every_combination() {
        let glyphs = [None, Some("star"), Some("🚀"), Some(" ")];
        let tints = [None, IconTint::of_slot(3), Some(IconTint::NoTint)];
        for own in glyphs.map(|glyph| tints.map(|tint| icon(glyph, tint))) {
            for own in own {
                for shared in glyphs.map(|glyph| tints.map(|tint| shared_icon(glyph, tint))) {
                    for shared in shared {
                        let alone = own.layered(None);
                        let drawn = own.layered(Some(&shared));
                        let is_from_file = (drawn.icon_glyph.as_ref(), drawn.icon_tint())
                            != (alone.icon_glyph.as_ref(), alone.icon_tint());
                        assert_eq!(
                            own.takes_icon_from(&shared),
                            is_from_file,
                            "{own:?} over {shared:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_folder_and_no_tint_are_stored_only_where_the_files_icon_would_show_through() {
        let file = shared_icon(Some("star"), BLUE);
        let covering = (Some(&file), Some("folder"), Some(IconTint::NoTint));
        for (over, glyph, tint) in [(None, None, None), covering] {
            let mut settings = icon(Some("bolt"), IconTint::of_slot(2));
            settings.pick_icon_glyph(None, over);
            settings.pick_icon_tint(None, over);

            assert_eq!(settings.icon_glyph.as_deref(), glyph);
            assert_eq!(settings.icon_tint, tint);
            let drawn = settings.layered(over);
            assert_eq!(drawn.icon_glyph.as_deref(), glyph);
            assert_eq!(drawn.icon_tint(), None);
        }
    }

    #[test]
    fn a_picked_glyph_and_tint_stand_over_the_files() {
        let file = shared_icon(Some("star"), BLUE);
        let mut settings = ProjectSettings::default();

        settings.pick_icon_glyph(Some("bolt"), Some(&file));
        settings.pick_icon_tint(Some(2), Some(&file));

        let drawn = settings.layered(Some(&file));
        assert_eq!(drawn.icon_glyph.as_deref(), Some("bolt"));
        assert_eq!(drawn.icon_tint(), Some(2));
        assert!(!settings.takes_icon_from(&file));
    }
}
