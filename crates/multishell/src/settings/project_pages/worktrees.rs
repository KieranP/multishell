//! A project's Worktrees page: how its new worktrees are made, and how a conflict is handed over.

use std::path::Path;

use gpui::{AnyElement, App, Context, Window};
use multishell_core::model::project::Project;
use multishell_git::USUAL_DEFAULT_BRANCH;

use super::ProjectPage;
use super::override_rows::{SwitchOverride, TextOverride};
use crate::git_state::{DefaultBranchSearch, default_branch_search, detected_default_branch_of};
use crate::hosts::Hosts;
use crate::services;
use crate::settings::host_tools::has_git;
use crate::settings::inherited::{FollowedValue, Inherited, container_caption, prefix_caption};
use crate::settings::location::SettingsSection;
use crate::settings::window::SettingsView;
use crate::words::t;

/// With no git on its host no scan will ever say.
fn base_branch_search<'a>(project: &Project, cx: &'a App) -> DefaultBranchSearch<'a> {
    match default_branch_search(project.id(), cx) {
        DefaultBranchSearch::Looking if !has_git(project.host.as_deref(), cx) => {
            DefaultBranchSearch::NoneFound
        }
        search => search,
    }
}

fn default_branch_caption(search: DefaultBranchSearch) -> String {
    match search {
        DefaultBranchSearch::Found(branch) => {
            t!(
                "project-merges-measured",
                branch = branch.short_name.as_str()
            )
        }
        DefaultBranchSearch::NoneFound => t!("project-no-merge-base"),
        DefaultBranchSearch::Looking => t!("project-merge-base-finding"),
    }
}

/// `detected` is what the scan found with the override set aside, which
/// `search` is not.
fn detected_default_branch(search: DefaultBranchSearch, detected: Option<&str>) -> String {
    match (search, detected) {
        (DefaultBranchSearch::Looking, _) => t!("inherited-detecting"),
        (_, Some(branch)) => t!("inherited-detected", branch = branch),
        (_, None) => t!("inherited-not-detected"),
    }
}

impl ProjectPage<'_> {
    pub(super) fn worktrees(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let defaults = self.workspace.worktree_defaults.clone();
        let settings = self.settings();
        let home = Hosts::client(self.project.host.as_deref(), cx)
            .and_then(|it| it.home().map(Path::to_owned));
        let directory = Inherited::new(
            self.file_in_force.worktree_directory.clone(),
            defaults.worktree_directory.clone(),
        );
        let path = self.text_row(
            view,
            TextOverride {
                id: "project-worktree-path",
                label: t!("project-worktree-path"),
                info: t!("project-worktree-path-info"),
                followed: directory
                    .shown_or(t!("inherited-default"))
                    .set_on(SettingsSection::WorktreesNew),
                seed: directory.value.clone(),
                placeholder: None,
                is_monospaced: false,
                caption: Some(container_caption(
                    &self.in_force,
                    directory.is_from_file && settings.worktree_directory.is_none(),
                    &defaults,
                    home.as_deref(),
                )),
                read: |settings| settings.worktree_directory.as_deref(),
                set: |settings, text| settings.worktree_directory = text,
            },
            window,
            cx,
        );
        let inherited_prefix = Inherited::new(
            self.file_in_force.branch_prefix.clone(),
            defaults.branch_prefix.clone(),
        );
        let prefix = self.text_row(
            view,
            TextOverride {
                id: "project-branch-prefix",
                label: t!("project-branch-prefix"),
                info: t!("project-branch-prefix-info"),
                followed: inherited_prefix
                    .shown_or(t!("worktrees-prefix-none"))
                    .set_on(SettingsSection::WorktreesNew),
                seed: inherited_prefix.value.clone(),
                placeholder: Some(t!("worktrees-prefix-none")),
                is_monospaced: false,
                caption: Some(prefix_caption(
                    &self.in_force,
                    inherited_prefix.is_from_file && settings.branch_prefix.is_none(),
                    &defaults,
                    home.as_deref(),
                )),
                read: |settings| settings.branch_prefix.as_deref(),
                set: |settings, text| settings.branch_prefix = text,
            },
            window,
            cx,
        );
        let search = base_branch_search(self.project, cx);
        let branch_caption = default_branch_caption(search);
        let detected =
            detected_default_branch(search, detected_default_branch_of(self.project.id(), cx));
        let branch_in_force = services::trunk_or_usual(self.project.id(), cx);
        let inherited_branch =
            Inherited::new(self.file_in_force.default_branch.clone(), String::new());
        let followed_branch = match inherited_branch.is_from_file {
            true => inherited_branch.shown_or(t!("option-none")),
            false => FollowedValue::global(detected),
        };
        let branch = self.text_row(
            view,
            TextOverride {
                id: "project-default-branch",
                label: t!("project-default-branch"),
                info: t!("project-default-branch-info"),
                followed: followed_branch,
                seed: branch_in_force,
                placeholder: Some(USUAL_DEFAULT_BRANCH.to_owned()),
                is_monospaced: false,
                caption: Some(branch_caption),
                read: |settings| settings.default_branch.as_deref(),
                set: |settings, text| settings.default_branch = text,
            },
            window,
            cx,
        );
        let has_agent = self.workspace.effective_agent_id(self.project).is_some();
        let global_sends = self.workspace.sends_conflicts_to_preferred_agent_globally();
        let conflicts = self.switch_row(
            SwitchOverride {
                id: "project-send-conflicts",
                label: t!("worktrees-send-conflicts"),
                info: t!("project-send-conflicts-info"),
                followed: Inherited::new(None, global_sends),
                set_on: Some(SettingsSection::WorktreesExisting),
                own: settings.sends_conflicts_to_preferred_agent,
                is_enabled: has_agent,
                caption: (!has_agent).then(|| t!("settings-agent-needed-project")),
                set: |settings, value| settings.sends_conflicts_to_preferred_agent = value,
            },
            cx,
        );
        vec![
            self.table(
                t!("project-table-new-worktrees"),
                vec![path, prefix, branch],
            ),
            self.table(t!("project-table-updating"), vec![conflicts]),
        ]
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::project::Project;

    use super::*;
    use crate::git_state::default_branch_for_test;
    use crate::settings::host_tools::hear_whether_git_is_missing;

    #[test]
    fn the_default_branch_is_looked_for_until_a_scan_names_it_or_finds_none() {
        let main = default_branch_for_test("origin/main");
        let words = |search, detected| {
            (
                detected_default_branch(search, detected),
                default_branch_caption(search),
            )
        };
        assert_eq!(
            words(DefaultBranchSearch::Looking, None),
            (t!("inherited-detecting"), t!("project-merge-base-finding"))
        );
        assert_eq!(
            words(DefaultBranchSearch::NoneFound, None),
            (t!("inherited-not-detected"), t!("project-no-merge-base"))
        );
        assert_eq!(
            words(DefaultBranchSearch::Found(&main), Some("main")),
            (
                t!("inherited-detected", branch = "main"),
                t!("project-merges-measured", branch = "origin/main")
            )
        );
    }

    #[test]
    fn a_base_branch_is_not_looked_for_on_a_host_without_git() {
        gpui::TestAppContext::single().update(|cx| {
            let project = Project::new(Path::new("/repos/demo"));
            assert_eq!(
                base_branch_search(&project, cx),
                DefaultBranchSearch::Looking
            );

            hear_whether_git_is_missing(None, true, cx);

            assert_eq!(
                base_branch_search(&project, cx),
                DefaultBranchSearch::NoneFound
            );
        });
    }

    #[test]
    fn detection_is_shown_whatever_the_override_names() {
        let develop = default_branch_for_test("develop");
        let main = t!("inherited-detected", branch = "main");

        for in_force in [
            DefaultBranchSearch::Found(&develop),
            DefaultBranchSearch::NoneFound,
        ] {
            assert_eq!(detected_default_branch(in_force, Some("main")), main);
            assert_eq!(
                detected_default_branch(in_force, None),
                t!("inherited-not-detected")
            );
        }
    }
}
