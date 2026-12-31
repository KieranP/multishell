//! A project's worktrees: listed by git on the project's host, kept in the store, and created and
//! removed in stages around their hooks. See docs/design/worktrees/.

#[cfg(test)]
mod alerts_tests;
mod auto_rename;
mod base_update;
mod creation;
#[cfg(test)]
mod creation_tests;
#[cfg(test)]
mod dropped_tests;
#[cfg(test)]
mod first_tab_tests;
mod folder_check;
mod folder_places;
mod hooks;
mod list_reads;
mod new_worktree_draft;
mod new_worktree_sheet;
mod refresh;
mod removal;
mod removal_dialog;
#[cfg(test)]
mod removal_question_tests;
mod removal_requests;
#[cfg(test)]
mod removal_tests;
mod selection;
mod setup;
#[cfg(test)]
mod shared_path_tests;
#[cfg(test)]
mod shared_settings_tests;
mod sort;
mod stage_view;
mod stages;
#[cfg(test)]
mod test_support;
mod worktree_tabs;
use std::path::PathBuf;

use gpui::App;
use multishell_core::integrations::pane_variables;
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::Worktree;
use multishell_core::model::worktree_placeholder::{PlaceholderValues, WorktreePlaceholder};
use multishell_daemon::control::{WorktreeControlId, control_id};

use crate::terminal::ShellHome;
use crate::words::t;
use crate::workspace_state::saved_workspace;

pub(crate) use auto_rename::{
    AutoRenameRefusal, AutoRenameState, auto_rename, auto_rename_state, can_auto_rename,
    clear_auto_rename_failure, forget_auto_renames_but, redraw_with_auto_renames,
    set_name_field_open,
};
#[cfg(test)]
pub(crate) use base_update::ConflictTab;
pub(crate) use base_update::{
    BaseUpdateStep, EndedUpdate, UpdateStop, abort_label, ask_to_abort, ask_to_update,
    base_update_step, can_update, forget_base_updates_but, send_conflicts_to_new_agent_tab,
    step_words, stop_help, stop_text, updatable_base, update_on_request, update_stop,
};
pub(crate) use creation::{
    BranchChoice, CreatedWorktree, CreationFailure, NewWorktree, create_worktree, planned_worktree,
};
#[cfg(test)]
pub(crate) use folder_check::{answer_folder_checks_for_test, lose_folder_for_test};
pub(crate) use folder_check::{folder_refusal, require_folder};
pub(crate) use hooks::HookVariable;
pub(crate) use new_worktree_sheet::{
    KEY_CONTEXT as SHEET_KEY_CONTEXT, NewWorktreeSheet, shortcuts as sheet_shortcuts,
};
pub(crate) use refresh::{
    Refreshed, is_git_missing, list_again_on_request, read_branches_again, refresh_project,
    refresh_project_on_request, tell_if_git_is_missing, unreadable_title,
};
pub(crate) use removal::{
    RemovalFailure, RemovalNotice, RemovalOrder, can_remove, refusal_to_begin_removal,
    remove_worktree,
};
pub(crate) use removal_dialog::ask_to_remove;
pub(crate) use selection::{
    owe_first_tab, select_in_view, select_in_view_and, select_or_alert,
    select_or_alert_with_no_first_tab, take_owed_first_tab,
};
pub(crate) use sort::in_drawn_order;
use sort::is_trunk;
pub(crate) use stage_view::{stage_view, stage_wording};
#[cfg(test)]
pub(crate) use stages::begin_creation_for_test;
pub(crate) use stages::{
    WorktreeStage, WorktreeStages, has_stage, is_being_made, is_being_written, stage_of,
    stop_in_project,
};
pub(crate) use worktree_tabs::{WorktreeTabs, active_worktrees, tabs_by_worktree};

/// Lists each project's worktrees, as launch does.
pub(crate) fn refresh_every_project(cx: &mut App) {
    refresh_projects_where(|_| true, cx);
}

/// Lists the worktrees of each project on `host`, as a connection to it opens.
pub(crate) fn refresh_host(host: &str, cx: &mut App) {
    refresh_projects_where(|project| project.host.as_deref() == Some(host), cx);
}

fn refresh_projects_where(is_wanted: impl Fn(&Project) -> bool, cx: &mut App) {
    let projects = saved_workspace(cx).into_iter().flat_map(|it| &it.projects);
    let wanted: Vec<ProjectId> = projects
        .filter(|it| is_wanted(it))
        .map(|it| it.id().clone())
        .collect();
    for project in wanted {
        refresh_project(project, cx).detach();
    }
}

/// What kind of checkout it is, as the dot's tooltip names it.
pub(crate) fn kind_text(worktree: &Worktree) -> String {
    if worktree.is_bare {
        t!("kind-bare")
    } else if worktree.is_detached() {
        t!("kind-detached", commit = worktree.name())
    } else if worktree.is_primary {
        t!("kind-main")
    } else {
        t!("kind-linked")
    }
}

/// `kind_text` for a spoken label, where it follows the name.
pub(crate) fn kind_text_in_sentence(worktree: &Worktree) -> String {
    if worktree.is_bare {
        t!("kind-bare-in-sentence")
    } else if worktree.is_detached() {
        t!("kind-detached-in-sentence", commit = worktree.name())
    } else if worktree.is_primary {
        t!("kind-main-in-sentence")
    } else {
        t!("kind-linked-in-sentence")
    }
}

/// On its project's default branch, which a removal never deletes.
pub(crate) fn is_on_trunk(worktree: &Worktree, cx: &App) -> bool {
    let trunk = crate::git_state::trunk_of(&worktree.project_id, cx);
    is_trunk(worktree.branch.as_deref(), trunk)
}

/// What an agent's flags and an action's script are told of the worktree.
pub(crate) fn placeholder_values(
    workspace: &SavedWorkspace,
    project: &Project,
    worktree: &Worktree,
) -> PlaceholderValues {
    let port = workspace.port_of(worktree.id());
    let name = workspace.display_name_of(worktree);
    PlaceholderValues::of(project, worktree, name, port)
}

/// Where its shells start, told its path, id and port.
pub(crate) fn shell_home(workspace: &SavedWorkspace, worktree: &Worktree) -> ShellHome {
    let folder = worktree.folder();
    let project = workspace.project(&worktree.project_id);
    let path = folder.display().to_string();
    let mut environment = vec![
        (
            pane_variables::WORKTREE_ID.to_owned(),
            control_id::worktree(folder).to_string(),
        ),
        (
            WorktreePlaceholder::WorktreePath.variable().to_owned(),
            path,
        ),
    ];
    if let Some(port) = workspace.port_of(worktree.id()) {
        environment.push((
            WorktreePlaceholder::Port.variable().to_owned(),
            port.to_string(),
        ));
    }
    ShellHome {
        directory: folder.to_path_buf(),
        environment,
        host: project.and_then(|it| it.host.clone()),
        shell: project
            .and_then(|it| workspace.shell_path_for(it))
            .map(PathBuf::from),
    }
}

pub(crate) fn worktree_with_control_id<'a>(
    workspace: &'a SavedWorkspace,
    id: &WorktreeControlId,
) -> Option<&'a Worktree> {
    workspace
        .worktrees
        .iter()
        .find(|it| control_id::worktree(it.id()) == *id)
}

#[cfg(test)]
pub(crate) use auto_rename::set_state_for_test as set_auto_rename_state_for_test;
#[cfg(test)]
pub(crate) use base_update::set_base_update_step_for_test;
#[cfg(test)]
pub(crate) use stages::{
    Stage, StageFailure, begin_for_test as begin_stage_for_test, dismiss as dismiss_stage_for_test,
    fail_for_test as fail_stage_for_test,
};

#[cfg(test)]
mod tests {
    use multishell_core::model::worktree::WorktreeId;
    use multishell_daemon::SessionState;
    use std::collections::{BTreeSet, HashMap};
    use std::path::Path;

    use multishell_core::model::project::Project;

    use super::sort::sorted_worktrees;
    use super::*;

    #[test]
    fn the_trunk_kept_from_removal_is_the_branch_git_resolved_not_main_or_master() {
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
        store.add_project(Path::new("/code/widgets"), None);
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            crate::git_state::hear_default_branch_for_test(
                ProjectId::new("/code/widgets"),
                Some(crate::git_state::default_branch_for_test("origin/develop")),
                cx,
            );
        });
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-develop"),
            ProjectId::new("/code/widgets"),
            "abc".to_owned(),
        );
        worktree.branch = Some("develop".to_owned());

        assert!(cx.update(|cx| is_on_trunk(&worktree, cx)));
        worktree.branch = Some("main".to_owned());
        assert!(!cx.update(|cx| is_on_trunk(&worktree, cx)));
    }

    #[test]
    fn a_worktree_is_active_with_any_terminal_or_any_reported_state() {
        let tabs = |terminal_count, state| WorktreeTabs {
            terminal_count,
            state,
            ..WorktreeTabs::default()
        };
        let worktrees = HashMap::from([
            (WorktreeId::new("/idle-terminal"), tabs(1, None)),
            (
                WorktreeId::new("/reported"),
                tabs(0, Some(SessionState::Done)),
            ),
            (WorktreeId::new("/quiet"), tabs(0, None)),
        ]);

        let active = active_worktrees(&worktrees);

        let expected = ["/idle-terminal", "/reported"].map(WorktreeId::new);
        assert_eq!(active, BTreeSet::from(expected));
    }

    #[test]
    fn a_worktrees_kind_names_a_detached_head_by_its_short_commit() {
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-worktrees/feat"),
            ProjectId::new("/code/widgets"),
            "abc1234def".to_owned(),
        );
        assert_eq!(kind_text(&worktree), "Detached at abc1234");
        worktree.branch = Some("feat".to_owned());
        assert_eq!(kind_text_in_sentence(&worktree), "linked worktree");
        worktree.is_primary = true;
        assert_eq!(kind_text(&worktree), "Main worktree");
    }

    #[test]
    fn the_trunk_row_is_the_branch_git_resolved_not_the_setting_as_typed() {
        let mut project = Project::new(Path::new("/code/widgets"));
        project.settings.default_branch = Some("origin/develop".to_owned());
        let row = |folder: &str, branch: &str| {
            let mut worktree = Worktree::new(
                Path::new(folder),
                project.id().clone(),
                "abc1234def".to_owned(),
            );
            worktree.branch = Some(branch.to_owned());
            worktree
        };
        let workspace = SavedWorkspace {
            worktrees: vec![row("/code/alpha", "alpha"), row("/code/develop", "develop")],
            projects: vec![project.clone()],
            ..SavedWorkspace::default()
        };

        let listed: Vec<&Worktree> = workspace.worktrees.iter().collect();
        let shown = sorted_worktrees(
            &workspace,
            project.settings.row_settings(None),
            &listed,
            &BTreeSet::new(),
            Some("develop"),
            |_| None,
        );

        let branches: Vec<_> = shown.iter().map(|it| it.branch.as_deref()).collect();
        assert_eq!(branches, [Some("develop"), Some("alpha")]);
    }

    #[test]
    fn a_shell_is_told_its_worktrees_id_path_and_port() {
        let worktree = Worktree::new(
            Path::new("/code/widgets"),
            ProjectId::new("/code/widgets"),
            "a".to_owned(),
        );
        let mut workspace = SavedWorkspace::default();
        workspace.port_blocks.insert(worktree.id().clone(), 1);

        let home = shell_home(&workspace, &worktree);

        assert_eq!(home.directory, Path::new("/code/widgets"));
        let id = control_id::worktree(Path::new("/code/widgets")).to_string();
        let port = workspace.port_of(worktree.id()).unwrap().to_string();
        assert_eq!(
            home.environment,
            [
                ("MULTISHELL_WORKTREE_ID", id.as_str()),
                ("MULTISHELL_WORKTREE_PATH", "/code/widgets"),
                ("MULTISHELL_PORT", port.as_str()),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
        );
    }

    #[test]
    fn a_worktrees_panes_start_the_shell_its_project_chose() {
        let mut project = Project::new(Path::new("/code/widgets"));
        project.settings.preferred_shell_id = Some("/opt/fish".to_owned());
        let worktree = Worktree::new(
            Path::new("/code/widgets"),
            ProjectId::new("/code/widgets"),
            "a".to_owned(),
        );
        let workspace = SavedWorkspace {
            projects: vec![project],
            preferred_shell_id: Some("/bin/bash".to_owned()),
            ..SavedWorkspace::default()
        };

        let home = shell_home(&workspace, &worktree);

        assert_eq!(home.shell.as_deref(), Some(Path::new("/opt/fish")));
    }
}
