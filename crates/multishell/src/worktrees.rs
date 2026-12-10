//! A project's worktrees: listed by git on the project's host, kept in the
//! store, and created and removed in stages around their hooks. See
//! Docs/design/worktrees/.

mod creation;
mod hooks;
mod new_worktree_sheet;
mod removal;
mod removal_dialog;
mod sort;
mod stage_view;
mod stages;

use std::collections::BTreeSet;

use gpui::{App, Task};
use multishell_core::model::project::ProjectId;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::worktree_placeholder::WorktreePlaceholder;
use multishell_daemon::control::control_id;
use multishell_daemon::{ListedWorktree, SessionState};
use serde_json::{Value, json};

use crate::app::log_error;
use crate::hosts::Hosts;
use crate::terminal::ShellHome;
use crate::workspace_state::{change, saved_workspace};

pub(crate) use creation::{CreationFailure, NewWorktree, create_worktree};
pub(crate) use new_worktree_sheet::{NewWorktreeSheet, NewWorktreeSheetEvent};
pub(crate) use removal::{RemovalFailure, RemovalOrder, remove_worktree};
pub(crate) use removal_dialog::ask_to_remove;
pub(crate) use sort::is_trunk;
pub(crate) use stage_view::stage_view;
pub(crate) use stages::{
    WorktreeStage, pending_creations, show_creation, shown_creation, stage_of,
};

const WORKTREE_ID_VARIABLE: &str = "MULTISHELL_WORKTREE_ID";

/// Lists each project's worktrees, as launch does.
pub(crate) fn refresh_every_project(cx: &mut App) {
    let projects: Vec<ProjectId> = saved_workspace(cx)
        .map(|workspace| {
            workspace
                .projects
                .iter()
                .map(|it| it.id().clone())
                .collect()
        })
        .unwrap_or_default();
    for project in projects {
        refresh_project(project, cx).detach();
    }
}

/// Replaces the project's worktrees with git's list, keeping those being
/// removed, and selects the main worktree where nothing is selected.
pub(crate) fn refresh_project(project: ProjectId, cx: &mut App) -> Task<()> {
    let Some(client) = Hosts::local(cx) else {
        return Task::ready(());
    };
    cx.spawn(async move |cx| {
        let listed = match client.list_worktrees(project.clone()).await {
            Ok(listed) => listed,
            Err(error) => return log_error("listing a project's worktrees", &error),
        };
        cx.update(|cx| {
            let removing = stages::being_removed(cx);
            let discovered = listed
                .into_iter()
                .map(|listed| stored_worktree(listed, &project))
                .collect();
            let forgotten = change(cx, |store| {
                store.replace_worktrees(discovered, &project, &removing)
            });
            stages::forget(&forgotten.unwrap_or_default(), cx);
            let has_selection = saved_workspace(cx)
                .is_some_and(|workspace| workspace.selected_worktree().is_some());
            if !has_selection {
                select_main_worktree(&project, cx);
            }
        });
    })
}

pub(crate) fn select_main_worktree(project: &ProjectId, cx: &mut App) {
    change(cx, |store| {
        let main = store
            .workspace()
            .worktrees_of(project)
            .find(|it| it.is_primary)
            .map(|it| it.id().clone());
        if main.is_some() {
            store.select_worktree(main.as_deref());
        }
    });
    show_creation(None, cx);
}

fn stored_worktree(listed: ListedWorktree, project: &ProjectId) -> Worktree {
    let mut worktree = Worktree::new(&listed.folder, project.clone(), listed.head);
    worktree.branch = listed.branch;
    worktree.is_primary = listed.is_primary;
    worktree.is_locked = listed.is_locked;
    worktree.is_initializing = listed.is_initializing;
    worktree.is_bare = listed.is_bare;
    worktree.created_at = listed.created_at;
    worktree
}

/// The user's name for its row, else its branch.
pub(crate) fn display_name(workspace: &SavedWorkspace, worktree: &Worktree) -> String {
    workspace
        .custom_worktree_names
        .get(worktree.id())
        .cloned()
        .unwrap_or_else(|| worktree.name())
}

/// The project's rows in the order the sort settings say, its hidden ones left out.
pub(crate) fn shown_worktrees<'a>(
    workspace: &'a SavedWorkspace,
    project: &'a ProjectId,
    active: &BTreeSet<WorktreeId>,
) -> Vec<&'a Worktree> {
    let Some(settings) = workspace.project(project).map(|it| &it.settings) else {
        return Vec::new();
    };
    let rule = sort::SortRule {
        order: settings
            .worktree_sort_order
            .unwrap_or(workspace.worktree_sort_order),
        shows_active_first: settings
            .shows_active_worktrees_first
            .unwrap_or(workspace.shows_active_worktrees_first),
        trunk: settings.default_branch.as_deref(),
    };
    let keys = workspace
        .worktrees_of(project)
        .filter(|it| !workspace.hidden_worktree_ids.contains(it.id()))
        .map(|worktree| sort::SortKey {
            worktree,
            name: display_name(workspace, worktree),
            is_active: active.contains(worktree.id()),
        })
        .collect();
    rule.sorted(keys)
}

/// Where its shells start, told its path, id and port as Swift's were.
pub(crate) fn shell_home(workspace: &SavedWorkspace, worktree: &Worktree) -> ShellHome {
    let folder = worktree.folder();
    let path = folder.display().to_string();
    let mut environment = vec![
        (WORKTREE_ID_VARIABLE.to_owned(), control_id::worktree(&path)),
        (
            WorktreePlaceholder::WorktreePath.variable().to_owned(),
            path,
        ),
    ];
    if let Some(port) = workspace.port_of(folder) {
        environment.push((
            WorktreePlaceholder::Port.variable().to_owned(),
            port.to_string(),
        ));
    }
    ShellHome {
        directory: folder.to_path_buf(),
        environment,
    }
}

pub(crate) fn worktree_with_control_id<'a>(
    workspace: &'a SavedWorkspace,
    id: &str,
) -> Option<&'a Worktree> {
    workspace
        .worktrees
        .iter()
        .find(|it| control_id::worktree(&it.id().display().to_string()) == id)
}

/// What the helper reads of one worktree's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WorktreeTabs {
    pub(crate) count: usize,
    pub(crate) state: Option<SessionState>,
    pub(crate) is_in_view: bool,
}

/// One line of `worktrees list`, as the Swift app printed it.
pub(crate) fn worktree_entry(
    workspace: &SavedWorkspace,
    worktree: &Worktree,
    tabs: WorktreeTabs,
    is_busy: bool,
) -> Value {
    let path = worktree.id().display().to_string();
    let mut entry = json!({
        "id": control_id::worktree(&path),
        "project": control_id::project(&worktree.project_id.display().to_string()),
        "name": display_name(workspace, worktree),
        "path": path,
        "isPrimary": worktree.is_primary,
        "isInView": tabs.is_in_view,
        "isBusy": is_busy,
        "tabCount": tabs.count,
    });
    if let Some(branch) = &worktree.branch {
        entry["branch"] = json!(branch);
    }
    if let Some(state) = tabs.state {
        entry["state"] = json!(state_word(state));
    }
    entry
}

/// As a report spells it.
fn state_word(state: SessionState) -> &'static str {
    match state {
        SessionState::Running => "running",
        SessionState::Waiting => "attention",
        SessionState::Done => "done",
        SessionState::Failed => "error",
    }
}

/// `worktrees show`'s answer: the list line, the port its shells get, and
/// any stage under way or failed. Status and merge land with step 7.
pub(crate) fn worktree_description(
    entry: Value,
    port: Option<i64>,
    stage: Option<&WorktreeStage>,
) -> Value {
    let mut description = entry;
    if let Some(port) = port {
        description["port"] = json!(port);
    }
    if let Some(stage) = stage {
        description["operation"] = stages::operation_record(stage);
    }
    description
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_daemon::control::pretty_json;

    use super::*;

    #[test]
    fn a_worktree_is_listed_with_the_swift_apps_fields_and_no_branch_when_detached() {
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-worktrees/feat"),
            Path::new("/code/widgets").to_path_buf(),
            "abc1234def".to_owned(),
        );
        let mut workspace = SavedWorkspace::default();
        workspace
            .custom_worktree_names
            .insert(worktree.id().clone(), "Login".to_owned());
        let tabs = WorktreeTabs {
            count: 2,
            state: Some(SessionState::Waiting),
            is_in_view: true,
        };

        let detached = worktree_entry(&workspace, &worktree, tabs, false);
        worktree.branch = Some("feat".to_owned());
        let on_branch = worktree_entry(&workspace, &worktree, WorktreeTabs::default(), true);

        assert_eq!(
            pretty_json(&detached).unwrap(),
            format!(
                "{{\n  \"id\" : \"{}\",\n  \"isBusy\" : false,\n  \"isInView\" : true,\n  \
                 \"isPrimary\" : false,\n  \"name\" : \"Login\",\n  \
                 \"path\" : \"/code/widgets-worktrees/feat\",\n  \"project\" : \"{}\",\n  \
                 \"state\" : \"attention\",\n  \"tabCount\" : 2\n}}",
                control_id::worktree("/code/widgets-worktrees/feat"),
                control_id::project("/code/widgets"),
            )
        );
        assert_eq!(on_branch["branch"], "feat");
        assert!(on_branch.get("state").is_none());
    }

    #[test]
    fn a_shell_is_told_its_worktrees_id_path_and_port() {
        let worktree = Worktree::new(
            Path::new("/code/widgets"),
            Path::new("/code/widgets").to_path_buf(),
            "a".to_owned(),
        );
        let mut workspace = SavedWorkspace::default();
        workspace.port_blocks.insert(worktree.id().clone(), 1);

        let home = shell_home(&workspace, &worktree);

        assert_eq!(home.directory, Path::new("/code/widgets"));
        let names: Vec<&str> = home
            .environment
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "MULTISHELL_WORKTREE_ID",
                "MULTISHELL_WORKTREE_PATH",
                "MULTISHELL_PORT"
            ]
        );
    }
}
