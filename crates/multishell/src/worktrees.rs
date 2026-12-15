//! A project's worktrees: listed by git on the project's host, kept in the
//! store, and created and removed in stages around their hooks. See
//! Docs/design/worktrees/.

mod auto_rename;
mod creation;
mod folder_check;
mod hooks;
mod list_reads;
mod new_worktree_draft;
mod new_worktree_sheet;
mod removal;
mod removal_dialog;
mod selection;
mod sort;
mod stage_view;
mod stages;

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::{Duration, SystemTime};

use gpui::{App, Task};
use multishell_core::model::project::ProjectId;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::id::SessionId;
use multishell_core::shared::utc_time::UtcTime;
use multishell_core::shared::worktree_placeholder::WorktreePlaceholder;
use multishell_daemon::control::control_id;
use multishell_daemon::{ListedWorktree, MergeState, SessionState, WorktreeStatus};
use serde_json::{Value, json};

use crate::app::log_error;
use crate::git_state::status_summary;
use crate::hosts::Hosts;
use crate::terminal::ShellHome;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
use list_reads::WorktreeListReads;

pub(crate) use auto_rename::{
    AutoRenameState, auto_rename, auto_rename_state, can_auto_rename, clear_auto_rename_failure,
    forget_auto_renames_but, set_name_field_open,
};
pub(crate) use creation::{CreationFailure, NewWorktree, create_worktree, planned_worktree};
pub(crate) use folder_check::require_folder;
#[cfg(test)]
pub(crate) use folder_check::{answer_folder_checks_for_test, lose_folder_for_test};
pub(crate) use new_worktree_draft::project_picker_labels;
pub(crate) use new_worktree_sheet::{NewWorktreeSheet, NewWorktreeSheetEvent};
pub(crate) use removal::{RemovalFailure, RemovalOrder, can_remove, remove_worktree};
pub(crate) use removal_dialog::ask_to_remove;
pub(crate) use selection::SettledSelection;
use sort::is_trunk;
pub(crate) use stage_view::{stage_view, stage_wording};
pub(crate) use stages::{
    WorktreeStage, WorktreeStages, pending_creations, show_creation, shown_creation, stage_of,
};

const WORKTREE_ID_VARIABLE: &str = "MULTISHELL_WORKTREE_ID";
const UNFINISHED_ADD_REREAD_INTERVAL: Duration = Duration::from_secs(30);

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

/// Lists the worktrees of each project on `host`, as a connection to it opens.
pub(crate) fn refresh_host(host: &str, cx: &mut App) {
    let projects: Vec<ProjectId> = saved_workspace(cx)
        .map(|workspace| {
            workspace
                .projects
                .iter()
                .filter(|it| it.host.as_deref() == Some(host))
                .map(|it| it.id().clone())
                .collect()
        })
        .unwrap_or_default();
    for project in projects {
        refresh_project(project, cx).detach();
    }
}

/// Replaces the project's worktrees with git's list, bar one a later list beat,
/// keeping those being removed; selects the main one where nothing is.
pub(crate) fn refresh_project(project: ProjectId, cx: &mut App) -> Task<()> {
    let Some(client) = Hosts::of_project(&project, cx) else {
        return Task::ready(());
    };
    let serial = cx.default_global::<WorktreeListReads>().begin();
    cx.spawn(async move |cx| {
        let listed = match client.list_worktrees(project.clone()).await {
            Ok(listed) => listed,
            Err(error) => return log_error("listing a project's worktrees", &error),
        };
        cx.update(|cx| {
            if !cx
                .default_global::<WorktreeListReads>()
                .lands(&project, serial)
            {
                return;
            }
            let removing = stages::being_removed(cx);
            let discovered: Vec<Worktree> = listed
                .into_iter()
                .map(|listed| stored_worktree(listed, &project))
                .collect();
            let has_unfinished_add = discovered.iter().any(|it| it.is_initializing);
            reread_while_unfinished(&project, has_unfinished_add, cx);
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

/// An add that died leaves git's mark with nothing in the records changing, so
/// the list is read again until the lock's age has the daemon call it finished.
fn reread_while_unfinished(project: &ProjectId, has_unfinished_add: bool, cx: &mut App) {
    let is_rereading = cx
        .default_global::<WorktreeListReads>()
        .unfinished_add_rereads
        .contains_key(project);
    if has_unfinished_add == is_rereading {
        return;
    }
    if !has_unfinished_add {
        cx.default_global::<WorktreeListReads>()
            .unfinished_add_rereads
            .remove(project);
        return;
    }
    let reread = project.clone();
    let rereading = cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(UNFINISHED_ADD_REREAD_INTERVAL)
                .await;
            cx.update(|cx| {
                let is_still_added = saved_workspace(cx)
                    .is_some_and(|workspace| workspace.project(&reread).is_some());
                if is_still_added {
                    refresh_project(reread.clone(), cx).detach();
                } else {
                    reread_while_unfinished(&reread, false, cx);
                }
            });
        }
    });
    cx.default_global::<WorktreeListReads>()
        .unfinished_add_rereads
        .insert(project.clone(), rereading);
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

/// What kind of checkout it is, as the dot's tooltip names it; `in_sentence`
/// for a spoken label, where it follows the name.
pub(crate) fn kind_text(worktree: &Worktree, in_sentence: bool) -> String {
    let short_head = worktree.name();
    match (
        worktree.is_bare,
        worktree.is_detached(),
        worktree.is_primary,
        in_sentence,
    ) {
        (true, _, _, false) => t!("kind-bare"),
        (true, _, _, true) => t!("kind-bare-in-sentence"),
        (_, true, _, false) => t!("kind-detached", commit = short_head),
        (_, true, _, true) => t!("kind-detached-in-sentence", commit = short_head),
        (_, _, true, false) => t!("kind-main"),
        (_, _, true, true) => t!("kind-main-in-sentence"),
        (_, _, false, false) => t!("kind-linked"),
        (_, _, false, true) => t!("kind-linked-in-sentence"),
    }
}

/// The user's name for its row, else its branch.
pub(crate) fn display_name(workspace: &SavedWorkspace, worktree: &Worktree) -> String {
    workspace
        .custom_worktree_names
        .get(worktree.id())
        .cloned()
        .unwrap_or_else(|| worktree.name())
}

/// On its project's default branch, which a removal never deletes.
pub(crate) fn is_on_trunk(worktree: &Worktree, cx: &App) -> bool {
    let trunk = crate::git_state::trunk_of(&worktree.project_id, cx);
    is_trunk(worktree.branch.as_deref(), trunk)
}

/// `worktrees`, all of `project`'s, in the order its sort settings say.
pub(crate) fn sorted_worktrees<'a>(
    workspace: &SavedWorkspace,
    project: &ProjectId,
    worktrees: &[&'a Worktree],
    active: &BTreeSet<WorktreeId>,
    trunk: Option<&str>,
    last_commit: impl Fn(&Worktree) -> Option<SystemTime>,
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
        trunk,
    };
    let keys = worktrees
        .iter()
        .map(|&worktree| sort::SortKey {
            worktree,
            name: display_name(workspace, worktree),
            is_active: active.contains(worktree.id()),
            last_commit: last_commit(worktree),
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
        host: workspace
            .project(&worktree.project_id)
            .and_then(|project| project.host.clone()),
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

/// What the helper and the sidebar read of one worktree's tabs: `worktrees
/// list` counts tabs of every kind, the sidebar's badge counts panes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WorktreeTabs {
    pub(crate) tab_count: usize,
    pub(crate) terminal_count: usize,
    pub(crate) state: Option<SessionState>,
    pub(crate) is_in_view: bool,
}

/// Worktrees with a shell at work or waiting, which the sort can put first.
pub(crate) fn active_worktrees(tabs: &HashMap<WorktreeId, WorktreeTabs>) -> BTreeSet<WorktreeId> {
    tabs.iter()
        .filter(|(_, tabs)| {
            matches!(
                tabs.state,
                Some(SessionState::Running | SessionState::Waiting)
            )
        })
        .map(|(id, _)| id.clone())
        .collect()
}

/// What each listed worktree's tabs come to, `state_of` giving the most
/// urgent state of its panes. One pass over the tabs, as the sidebar asks each frame.
pub(crate) fn tabs_by_worktree(
    workspace: &SavedWorkspace,
    state_of: impl Fn(&Path, &[SessionId]) -> Option<SessionState>,
) -> HashMap<WorktreeId, WorktreeTabs> {
    let mut sessions: HashMap<&Path, Vec<SessionId>> = HashMap::new();
    for session in &workspace.sessions {
        sessions
            .entry(&session.worktree_id)
            .or_default()
            .push(session.id);
    }
    let mut tab_counts: HashMap<&Path, usize> = HashMap::new();
    for group in &workspace.tab_groups {
        *tab_counts.entry(&group.worktree_id).or_default() +=
            workspace.tabs_in_group(group.id).len();
    }
    workspace
        .worktrees
        .iter()
        .map(|worktree| {
            let id = worktree.id();
            let panes = sessions.get(id.as_path()).map_or(&[][..], Vec::as_slice);
            let tabs = WorktreeTabs {
                tab_count: tab_counts.get(id.as_path()).copied().unwrap_or_default(),
                terminal_count: panes.len(),
                state: state_of(id, panes),
                is_in_view: workspace.selected_worktree_id.as_ref() == Some(id),
            };
            (id.clone(), tabs)
        })
        .collect()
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
        "tabCount": tabs.tab_count,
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
pub(crate) fn state_word(state: SessionState) -> &'static str {
    match state {
        SessionState::Running => "running",
        SessionState::Waiting => "attention",
        SessionState::Done => "done",
        SessionState::Failed => "error",
    }
}

/// What `worktrees show` adds of git's state to the list line.
pub(crate) struct GitDescription<'a> {
    pub(crate) status: Option<&'a WorktreeStatus>,
    /// Read for this answer; `false` where git failed or the worktree is busy,
    /// `status` then being the last read.
    pub(crate) is_status_fresh: bool,
    pub(crate) merge: Option<&'a MergeState>,
    /// Seconds since the epoch.
    pub(crate) last_commit: Option<i64>,
}

/// `worktrees show`'s answer, as the Swift app printed it: the list line, the
/// port its shells get, its git state and any stage under way or failed.
pub(crate) fn worktree_description(
    entry: Value,
    port: Option<i64>,
    stage: Option<&WorktreeStage>,
    git: &GitDescription,
) -> Value {
    let mut description = entry;
    if let Some(port) = port {
        description["port"] = json!(port);
    }
    if let Some(status) = git.status {
        description["status"] = status_record(status);
    }
    description["isStatusFresh"] = json!(git.is_status_fresh);
    description["merge"] = json!(match git.merge {
        Some(MergeState::Merged { .. }) => "merged",
        Some(MergeState::Unmerged) => "unmerged",
        None => "unknown",
    });
    if let Some(MergeState::Merged { into, .. }) = git.merge {
        description["mergedInto"] = json!(into);
    }
    if let Some(seconds) = git.last_commit.and_then(|it| u64::try_from(it).ok()) {
        description["lastCommit"] = json!(UtcTime::from_unix_seconds(seconds).iso_8601());
    }
    if let Some(stage) = stage {
        description["operation"] = stages::operation_record(stage);
    }
    description
}

/// The counts the row's badge reads, and the words for them.
fn status_record(status: &WorktreeStatus) -> Value {
    let mut record = json!({
        "changedFiles": status.changed_files,
        "insertions": status.insertions,
        "deletions": status.deletions,
        "unscoredFiles": status.unscored_files,
        "ahead": status.ahead,
        "behind": status.behind,
        "summary": status_summary(status),
    });
    if let Some(branch) = &status.branch {
        record["branch"] = json!(branch);
    }
    record
}

#[cfg(test)]
pub(crate) use auto_rename::set_state_for_test as set_auto_rename_state_for_test;

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use multishell_core::model::project::Project;
    use multishell_core::model::session::TerminalSession;
    use multishell_core::model::tabs::{PaneNode, TabGroup, TerminalTab};
    use multishell_core::shared::layout::SplitAxis;
    use multishell_daemon::control::pretty_json;

    use super::*;

    #[test]
    fn the_trunk_kept_from_removal_is_the_branch_git_resolved_not_main_or_master() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) = multishell_core::store::WorkspaceStore::restored_from(
            multishell_core::store::StateFile::new(folder.path().join("state.json")),
        );
        store.add_project(Path::new("/code/widgets"), None);
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            crate::git_state::hear_default_branch_for_test(
                PathBuf::from("/code/widgets"),
                multishell_daemon::DefaultBranchName {
                    short_name: "origin/develop".to_owned(),
                    name_without_remote: "develop".to_owned(),
                },
                cx,
            );
        });
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-develop"),
            PathBuf::from("/code/widgets"),
            "abc".to_owned(),
        );
        worktree.branch = Some("develop".to_owned());

        assert!(cx.update(|cx| is_on_trunk(&worktree, cx)));
        worktree.branch = Some("main".to_owned());
        assert!(!cx.update(|cx| is_on_trunk(&worktree, cx)));
    }

    #[test]
    fn a_worktrees_kind_names_a_detached_head_by_its_short_commit() {
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-worktrees/feat"),
            Path::new("/code/widgets").to_path_buf(),
            "abc1234def".to_owned(),
        );
        assert_eq!(kind_text(&worktree, false), "Detached at abc1234");
        worktree.branch = Some("feat".to_owned());
        assert_eq!(kind_text(&worktree, true), "linked worktree");
        worktree.is_primary = true;
        assert_eq!(kind_text(&worktree, false), "Main worktree");
    }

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
            tab_count: 2,
            terminal_count: 3,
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
    fn a_split_tab_is_one_tab_to_the_helper() {
        let project = Project::new(Path::new("/code/widgets"));
        let worktree = Worktree::new(project.folder(), project.id().clone(), "a".to_owned());
        let id = worktree.id().clone();
        let sessions = [1, 2].map(|_| TerminalSession::new(id.clone(), id.clone(), String::new()));
        let mut group = TabGroup::new(id.clone());
        let root = PaneNode::Split {
            axis: SplitAxis::Horizontal,
            children: sessions
                .iter()
                .map(|it| PaneNode::Terminal(it.id))
                .collect(),
            weights: vec![1.0, 1.0],
        };
        let tab = TerminalTab::new(id.clone(), group.id, root, sessions[0].id);
        group.tab_order.push(tab.id);
        let workspace = SavedWorkspace {
            projects: vec![project],
            worktrees: vec![worktree.clone()],
            sessions: sessions.to_vec(),
            tabs: vec![tab],
            tab_groups: vec![group],
            ..SavedWorkspace::default()
        };

        let tabs = tabs_by_worktree(&workspace, |_, _| None)[&id];

        assert_eq!(
            worktree_entry(&workspace, &worktree, tabs, false)["tabCount"],
            1
        );
    }

    #[test]
    fn a_description_carries_the_status_merge_and_last_commit_beside_the_list_line() {
        let status = WorktreeStatus {
            branch: Some("feat".to_owned()),
            changed_files: 1,
            insertions: 4,
            deletions: 2,
            ..WorktreeStatus::default()
        };
        let merged = MergeState::Merged {
            evidence: multishell_daemon::MergeEvidence::Ancestor,
            into: "origin/main".to_owned(),
        };
        let git = GitDescription {
            status: Some(&status),
            is_status_fresh: true,
            merge: Some(&merged),
            last_commit: Some(1_700_000_000),
        };

        let described = worktree_description(json!({"id": "w"}), Some(3000), None, &git);

        assert_eq!(
            pretty_json(&described).unwrap(),
            "{\n  \"id\" : \"w\",\n  \"isStatusFresh\" : true,\n  \
             \"lastCommit\" : \"2023-11-14T22:13:20Z\",\n  \"merge\" : \"merged\",\n  \
             \"mergedInto\" : \"origin/main\",\n  \"port\" : 3000,\n  \"status\" : {\n    \
             \"ahead\" : 0,\n    \"behind\" : 0,\n    \"branch\" : \"feat\",\n    \
             \"changedFiles\" : 1,\n    \"deletions\" : 2,\n    \"insertions\" : 4,\n    \
             \"summary\" : \"+4 −2\",\n    \"unscoredFiles\" : 0\n  }\n}"
        );
        let unread = GitDescription {
            status: None,
            is_status_fresh: false,
            merge: None,
            last_commit: None,
        };
        let described = worktree_description(json!({}), None, None, &unread);
        assert_eq!(described["merge"], "unknown");
        assert!(described.get("status").is_none());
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
            project.id(),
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
