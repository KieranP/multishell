//! The helper's requests about projects and their rows in the sidebar.

use std::path::PathBuf;

use gpui::{App, Context, Window};
use multishell_core::model::project::{HostName, ProjectId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::shared::id::PaneId;
use multishell_core::shared::layout::ProjectPlacement;
use multishell_daemon::control::{ControlRefusal, ControlReply, ProjectControlId, control_id};
use serde_json::{Value, json};

use super::pending_answer::PendingAnswer;
use super::{json_reply, no_window};
use crate::agent_launch;
use crate::ask_failure::host_away_alert;
use crate::projects::{self, FetchFailure};
use crate::sidebar::Sidebar;
use crate::words::t;
use crate::workspace::workspace_window;
use crate::workspace_state::saved_workspace;
use crate::worktrees::{Refreshed, list_again_on_request, unreadable_title};

pub(super) fn project_with_control_id<'a>(
    workspace: &'a SavedWorkspace,
    id: &ProjectControlId,
) -> Option<&'a ProjectId> {
    workspace
        .projects
        .iter()
        .map(|project| project.id())
        .find(|project| control_id::project(project) == *id)
}

pub(super) fn named_project(id: &ProjectControlId, cx: &App) -> Result<ProjectId, ControlRefusal> {
    saved_workspace(cx)
        .and_then(|workspace| project_with_control_id(workspace, id))
        .cloned()
        .ok_or_else(|| ControlRefusal::NoProject { id: id.to_owned() })
}

pub(super) fn list_projects(cx: &App) -> ControlReply {
    match saved_workspace(cx) {
        Some(workspace) => json_reply(&project_entries(workspace, |project| {
            projects::is_missing(project, cx)
        })),
        None => json_reply(&json!([])),
    }
}

fn project_entries(workspace: &SavedWorkspace, is_missing: impl Fn(&ProjectId) -> bool) -> Value {
    let entries: Vec<Value> = workspace
        .projects
        .iter()
        .map(|project| {
            let path = project.id().display().to_string();
            let mut entry = json!({
                "id": control_id::project(project.id()),
                "isMissing": is_missing(project.id()),
                "name": project.name(),
                "path": path,
                "worktreeCount": workspace.worktrees_of(project.id()).count(),
            });
            if let Some(host) = &project.host {
                entry["host"] = json!(host);
            }
            entry
        })
        .collect();
    Value::Array(entries)
}

/// Replied once git has named the repository.
/// On the host the request names, else the host of the helper that asked.
pub(super) fn add_project(
    path: String,
    host: Option<HostName>,
    pending: PendingAnswer,
    cx: &mut App,
) {
    let adding = projects::add_project(PathBuf::from(&path), host.clone(), cx);
    cx.spawn(async move |_| {
        let reply = match adding.await {
            Ok(id) => json_reply(&json!({
                "id": control_id::project(&id)
            })),
            Err(refusal) => {
                let words = projects::not_added_alert(&refusal, &path, host.as_deref());
                ControlReply::refused(words.into())
            }
        };
        pending.answer(reply);
    })
    .detach();
}

pub(super) fn remove_project(
    id: &ProjectControlId,
    force: bool,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let project = named_project(id, cx)?;
    let closed: Vec<PaneId> = saved_workspace(cx)
        .map(|workspace| {
            projects::worktrees_closed_by_removing(workspace, &project)
                .into_iter()
                .flat_map(|worktree| workspace.sessions_in(worktree))
                .map(|session| session.id)
                .collect()
        })
        .unwrap_or_default();
    if !force && agent_launch::is_agent_working_in(&closed, cx) {
        return Err(ControlRefusal::AgentWorking {});
    }
    projects::remove_project(&project, cx);
    Ok(())
}

pub(super) fn move_project(
    id: &ProjectControlId,
    placement: ProjectPlacement,
    anchor: &ProjectControlId,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let moving = named_project(id, cx)?;
    let anchor = named_project(anchor, cx)?;
    if moving == anchor {
        return Err(ControlRefusal::ProjectBesideItself { id: id.to_owned() });
    }
    projects::move_project(&moving, placement, &anchor, cx);
    Ok(())
}

pub(super) fn set_expanded(
    id: &ProjectControlId,
    is_expanded: bool,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let project = named_project(id, cx)?;
    in_sidebar(cx, |sidebar, _, cx| {
        sidebar.set_expanded(&project, is_expanded, cx);
    })
}

pub(super) fn set_hidden_section_expanded(
    id: &ProjectControlId,
    is_expanded: bool,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let project = named_project(id, cx)?;
    let has_hidden = saved_workspace(cx).is_some_and(|workspace| {
        workspace
            .worktrees_of(&project)
            .any(|worktree| workspace.is_hidden(worktree))
    });
    if !has_hidden {
        return Err(ControlRefusal::NoHiddenWorktrees { id: id.to_owned() });
    }
    in_sidebar(cx, |sidebar, _, cx| {
        sidebar.set_hidden_section_expanded(&project, is_expanded, cx);
    })
}

/// Replied once the worktrees and merges are read again; a second one meanwhile at once.
pub(super) fn fetch_project(id: &ProjectControlId, pending: PendingAnswer, cx: &mut App) {
    let project = match named_project(id, cx) {
        Ok(project) => project,
        Err(refusal) => return pending.refuse(refusal),
    };
    let fetching = projects::fetch(project, cx);
    cx.spawn(async move |_| {
        let reply = match fetching.await {
            Ok(()) => ControlReply::done(),
            Err(FetchFailure::NoGit) => ControlReply::refused(ControlRefusal::GitNotFound {}),
            Err(FetchFailure::Failed(words)) => ControlReply::refused(words.into()),
        };
        pending.answer(reply);
    })
    .detach();
}

pub(super) fn filter_sidebar(text: &str, cx: &mut App) -> Result<(), ControlRefusal> {
    in_sidebar(cx, |sidebar, window, cx| {
        sidebar.set_filter_text(text, window, cx);
    })
}

pub(super) fn list_sidebar(cx: &App) -> ControlReply {
    match workspace_window(cx).and_then(|handle| handle.read(cx).ok()) {
        Some(workspace) => json_reply(&workspace.sidebar().read(cx).record(cx)),
        None => no_window(),
    }
}

fn in_sidebar(
    cx: &mut App,
    work: impl FnOnce(&mut Sidebar, &mut Window, &mut Context<Sidebar>),
) -> Result<(), ControlRefusal> {
    let handle = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    handle
        .update(cx, |workspace, window, cx| {
            let sidebar = workspace.sidebar().clone();
            sidebar.update(cx, |sidebar, cx| work(sidebar, window, cx));
        })
        .map_err(|_| ControlRefusal::NoWindow {})
}

/// Answers once git has, with what the window's own Refresh says in an alert.
pub(super) fn refresh_project(id: ProjectControlId, pending: PendingAnswer, cx: &mut App) {
    let project = match named_project(&id, cx) {
        Ok(project) => project,
        Err(refusal) => return pending.refuse(refusal),
    };
    let listing = list_again_on_request(project.clone(), cx);
    cx.spawn(async move |cx| {
        let refreshed = listing.await;
        let answer = cx.update(|cx| refresh_outcome(id, &project, refreshed, cx));
        pending.answer(answer.into());
    })
    .detach();
}

fn refresh_outcome(
    id: ProjectControlId,
    project: &ProjectId,
    refreshed: Refreshed,
    cx: &App,
) -> Result<(), ControlRefusal> {
    let Some(stored) = saved_workspace(cx).and_then(|workspace| workspace.project(project)) else {
        return Err(ControlRefusal::NoProject { id });
    };
    let alert = |title: String, message: String| Err(ControlRefusal::Alert { title, message });
    match refreshed {
        Refreshed::Listed | Refreshed::Overtaken => Ok(()),
        Refreshed::NoGit => Err(ControlRefusal::GitNotFound {}),
        Refreshed::FolderGone => Err(ControlRefusal::ProjectFolderMissing { id }),
        Refreshed::Unreadable { said, .. } => alert(unreadable_title(project), said),
        Refreshed::Failed(said) => alert(t!("error-something-went-wrong"), said),
        Refreshed::HostAway => Err(host_away_alert(stored.host.as_deref(), cx).into()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use gpui::{TestAppContext, WindowHandle};
    use multishell_core::model::project::Project;
    use multishell_core::model::worktree::{Worktree, WorktreeId};
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_daemon::control::pretty_json;
    use multishell_ui::appearance::set_default_appearance_for_test;

    use super::*;
    use crate::alert_words::{AlertWords, git_not_found};
    use crate::projects::ProjectNotAdded;
    use crate::workspace::Workspace;
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::workspace_state::set_store_for_test;

    const WIDGETS: &str = "/repos/widgets";
    const FEATURE: &str = "/repos/feature";
    const SITE: &str = "/repos/site";

    /// Two projects, the first with a hidden worktree beside its main one.
    fn window() -> (tempfile::TempDir, TestAppContext, WindowHandle<Workspace>) {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        for project in [WIDGETS, SITE] {
            store.add_project(Path::new(project), None);
        }
        let worktrees = [WIDGETS, FEATURE].map(|path| {
            let branch = path.trim_start_matches("/repos/").to_owned();
            let mut worktree =
                Worktree::new(Path::new(path), ProjectId::new(WIDGETS), "abc".to_owned());
            worktree.branch = Some(branch);
            worktree
        });
        store.replace_worktrees(
            worktrees.to_vec(),
            &ProjectId::new(WIDGETS),
            &BTreeSet::new(),
        );
        store.set_hidden(&WorktreeId::new(FEATURE), true);
        let mut cx = TestAppContext::single();
        let terminal_home = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            set_store_for_test(store, cx);
            crate::terminal::init_for_test(terminal_home.path(), cx);
            set_default_appearance_for_test(cx);
        });
        let window = cx.add_window(Workspace::new);
        cx.run_until_parked();
        (folder, cx, window)
    }

    fn id(project: &str) -> ProjectControlId {
        control_id::project(project)
    }

    fn sidebar(cx: &mut TestAppContext) -> Value {
        cx.run_until_parked();
        let window = cx.read(workspace_window).unwrap();
        window
            .update(cx, |workspace, _, cx| {
                workspace.sidebar().read(cx).record(cx)
            })
            .unwrap()
    }

    fn names(rows: &Value) -> Vec<&str> {
        let rows = rows.as_array().unwrap();
        rows.iter().map(|it| it["name"].as_str().unwrap()).collect()
    }

    #[test]
    fn the_sidebar_is_listed_with_a_hidden_worktree_only_once_its_section_is_open() {
        let (_folder, mut cx, _) = window();
        cx.update(|cx| set_expanded(&id(WIDGETS), true, cx))
            .unwrap();
        let shut = sidebar(&mut cx);
        let widgets = &shut["projects"][0];
        assert_eq!(widgets["id"], json!(id(WIDGETS)));
        assert_eq!(names(&widgets["worktrees"]), ["widgets"]);
        assert_eq!(widgets["hiddenWorktreeCount"], json!(1));
        assert_eq!(widgets["hiddenWorktrees"], json!([]));

        cx.update(|cx| set_hidden_section_expanded(&id(WIDGETS), true, cx))
            .unwrap();
        let open = sidebar(&mut cx);
        assert_eq!(names(&open["projects"][0]["hiddenWorktrees"]), ["feature"]);

        cx.update(|cx| set_expanded(&id(WIDGETS), false, cx))
            .unwrap();
        let collapsed = sidebar(&mut cx);
        assert_eq!(collapsed["projects"][0]["worktrees"], json!([]));
        assert_eq!(collapsed["projects"][0]["hiddenWorktrees"], json!([]));
    }

    #[test]
    fn a_hidden_row_is_refused_for_a_project_that_hides_no_worktree() {
        let (_folder, cx, _) = window();
        let answer = cx.update(|cx| set_hidden_section_expanded(&id(SITE), true, cx));
        let refusal = ControlRefusal::NoHiddenWorktrees { id: id(SITE) };
        assert_eq!(answer, Err(refusal));
    }

    #[test]
    fn a_filter_set_by_the_helper_narrows_the_list_without_taking_the_keyboard() {
        let (_folder, mut cx, window) = window();
        let focused_before = window
            .update(&mut cx, |_, window, cx| window.focused(cx))
            .unwrap();

        cx.update(|cx| filter_sidebar("site", cx)).unwrap();
        let listed = sidebar(&mut cx);
        assert_eq!(listed["filterText"], json!("site"));
        assert_eq!(names(&listed["projects"]), ["site"]);
        let focused = window
            .update(&mut cx, |_, window, cx| window.focused(cx))
            .unwrap();
        assert_eq!(focused, focused_before);

        cx.update(|cx| filter_sidebar("nothing like it", cx))
            .unwrap();
        assert!(sidebar(&mut cx)["emptyMessage"].is_string());

        cx.update(|cx| filter_sidebar("", cx)).unwrap();
        let cleared = sidebar(&mut cx);
        assert_eq!(cleared["filterText"], json!(""));
        assert_eq!(names(&cleared["projects"]), ["widgets", "site"]);
    }

    #[test]
    fn a_project_collapsed_under_the_filter_keeps_its_stored_chevron() {
        let (_folder, mut cx, _) = window();
        cx.update(|cx| {
            set_expanded(&id(WIDGETS), true, cx).unwrap();
            filter_sidebar("widgets", cx).unwrap();
        });
        cx.run_until_parked();

        cx.update(|cx| set_expanded(&id(WIDGETS), false, cx))
            .unwrap();
        let filtered = sidebar(&mut cx);
        assert_eq!(filtered["projects"][0]["isExpanded"], json!(false));

        cx.update(|cx| filter_sidebar("", cx)).unwrap();
        let cleared = sidebar(&mut cx);
        assert_eq!(cleared["projects"][0]["isExpanded"], json!(true));
    }

    #[test]
    fn a_project_moves_beside_another_but_not_itself_and_removing_takes_it_out() {
        let (_folder, mut cx, _) = window();
        let (widgets, site) = (id(WIDGETS), id(SITE));
        let beside_itself = cx.update(|cx| move_project(&site, ProjectPlacement::Above, &site, cx));
        let refusal = ControlRefusal::ProjectBesideItself { id: site.clone() };
        assert_eq!(beside_itself, Err(refusal));

        cx.update(|cx| move_project(&site, ProjectPlacement::Above, &widgets, cx))
            .unwrap();
        assert_eq!(names(&sidebar(&mut cx)["projects"]), ["site", "widgets"]);

        cx.update(|cx| remove_project(&site, false, cx)).unwrap();
        assert_eq!(names(&sidebar(&mut cx)["projects"]), ["widgets"]);
        let gone = cx.update(|cx| remove_project(&site, false, cx));
        let refusal = ControlRefusal::NoProject { id: site };
        assert_eq!(gone, Err(refusal));
    }

    #[test]
    fn a_refresh_of_a_project_git_cannot_read_is_refused_in_gits_words() {
        let (_folder, mut cx, _) = window();
        let project = ProjectId::new(WIDGETS);
        let outcome = |refreshed, cx: &mut TestAppContext| {
            cx.update(|cx| refresh_outcome(id(WIDGETS), &project, refreshed, cx))
        };
        let unreadable = Refreshed::Unreadable {
            said: "fatal: not a git repository".to_owned(),
            is_news: true,
        };
        assert_eq!(
            outcome(unreadable, &mut cx),
            Err(ControlRefusal::Alert {
                title: unreadable_title(&project),
                message: "fatal: not a git repository".to_owned(),
            })
        );
        assert_eq!(
            outcome(Refreshed::FolderGone, &mut cx),
            Err(ControlRefusal::ProjectFolderMissing { id: id(WIDGETS) })
        );
        assert_eq!(outcome(Refreshed::Listed, &mut cx), Ok(()));
    }

    #[test]
    fn a_project_not_added_is_refused_with_the_alerts_words() {
        let refused = |failure: &ProjectNotAdded, host| {
            ControlRefusal::from(projects::not_added_alert(failure, "/repos/demo", host))
        };
        let no_git = refused(&ProjectNotAdded::NoGit, None);
        let away = ProjectNotAdded::HostAway(Some("ssh: timed out".to_owned()));
        let away = refused(&away, Some("box"));

        let AlertWords { title, message } = git_not_found(None);
        assert_eq!(no_git, ControlRefusal::Alert { title, message });
        let title = t!("error-host-unreachable-title", host = "box");
        let message = "ssh: timed out".to_owned();
        assert_eq!(away, ControlRefusal::Alert { title, message });
    }

    #[test]
    fn the_helper_is_refused_a_project_not_in_the_sidebar_and_given_one_that_is() {
        let (_folder, store) = store_with_one_project();
        let (cx, _window) = window_over(store);

        cx.update(|cx| {
            let listed = saved_workspace(cx).unwrap().projects[0].id().clone();
            let id = control_id::project(&listed);
            assert_eq!(named_project(&id, cx), Ok(listed));
            assert_eq!(
                named_project(&"p-00000000".into(), cx),
                Err(ControlRefusal::NoProject {
                    id: "p-00000000".into()
                })
            );
        });
    }

    #[test]
    fn a_project_on_another_host_is_listed_with_its_host_and_one_here_without() {
        let mut remote = Project::new(Path::new("/srv/api"));
        remote.host = Some("build-box".to_owned());
        let workspace = SavedWorkspace {
            projects: vec![remote, Project::new(Path::new("/code/site"))],
            ..SavedWorkspace::default()
        };

        let listed = project_entries(&workspace, |_| false);

        assert_eq!(listed[0]["host"], json!("build-box"));
        assert!(listed[1].get("host").is_none());
    }

    #[test]
    fn each_project_is_listed_with_its_id_name_path_worktree_count_and_whether_it_is_missing() {
        let widgets = Project::new(Path::new("/code/widgets"));
        let gone = Project::new(Path::new("/code/gone"));
        let worktree = Worktree::new(
            Path::new("/code/widgets"),
            widgets.id().clone(),
            "a".to_owned(),
        );
        let workspace = SavedWorkspace {
            projects: vec![widgets, gone.clone()],
            worktrees: vec![worktree],
            ..SavedWorkspace::default()
        };

        let listed = project_entries(&workspace, |project| project == gone.id());

        assert_eq!(
            pretty_json(&listed).unwrap(),
            format!(
                "[\n  {{\n    \"id\" : \"{}\",\n    \"isMissing\" : false,\n    \
                 \"name\" : \"widgets\",\n    \"path\" : \"/code/widgets\",\n    \
                 \"worktreeCount\" : 1\n  }},\n  {{\n    \"id\" : \"{}\",\n    \
                 \"isMissing\" : true,\n    \"name\" : \"gone\",\n    \
                 \"path\" : \"/code/gone\",\n    \"worktreeCount\" : 0\n  }}\n]",
                control_id::project("/code/widgets"),
                control_id::project("/code/gone"),
            )
        );
    }
}
