//! The helper's requests about projects and their rows in the sidebar.

use gpui::{App, Context, Window};
use multishell_core::model::project::ProjectId;
use multishell_core::shared::id::SessionId;
use multishell_core::shared::layout::ProjectPlacement;
use multishell_daemon::control::{ControlRefusal, ControlReply};
use multishell_daemon::{Client, ClientError, WindowAsk};

use super::{json_reply, main_window, no_window, project_with_control_id};
use crate::agent_launch;
use crate::projects::{self, FetchFailure, unreachable_reason};
use crate::sidebar::Sidebar;
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::{Refreshed, list_again_on_request, unreadable_title};

pub(super) fn named_project(id: &str, cx: &App) -> Result<ProjectId, ControlRefusal> {
    saved_workspace(cx)
        .and_then(|workspace| project_with_control_id(workspace, id))
        .cloned()
        .ok_or_else(|| ControlRefusal::NoProject { id: id.to_owned() })
}

fn reply(done: Result<(), ControlRefusal>) -> ControlReply {
    match done {
        Ok(()) => ControlReply::done(),
        Err(refusal) => ControlReply::refused(refusal),
    }
}

pub(super) fn remove_project(id: &str, force: bool, cx: &mut App) -> ControlReply {
    reply(removed(id, force, cx))
}

fn removed(id: &str, force: bool, cx: &mut App) -> Result<(), ControlRefusal> {
    let project = named_project(id, cx)?;
    let closed: Vec<SessionId> = saved_workspace(cx)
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
    id: &str,
    placement: ProjectPlacement,
    anchor: &str,
    cx: &mut App,
) -> ControlReply {
    reply(moved(id, placement, anchor, cx))
}

fn moved(
    id: &str,
    placement: ProjectPlacement,
    anchor: &str,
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

pub(super) fn set_expanded(id: &str, is_expanded: bool, cx: &mut App) -> ControlReply {
    let project = match named_project(id, cx) {
        Ok(project) => project,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    in_sidebar(cx, |sidebar, _, cx| {
        sidebar.set_expanded(&project, is_expanded, cx);
    })
}

pub(super) fn set_hidden_section_expanded(
    id: &str,
    is_expanded: bool,
    cx: &mut App,
) -> ControlReply {
    let project = match named_project(id, cx) {
        Ok(project) => project,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    let has_hidden = saved_workspace(cx).is_some_and(|workspace| {
        workspace
            .worktrees_of(&project)
            .any(|it| workspace.hidden_worktree_ids.contains(it.id()))
    });
    if !has_hidden {
        return ControlReply::refused(ControlRefusal::NoHiddenWorktrees { id: id.to_owned() });
    }
    in_sidebar(cx, |sidebar, _, cx| {
        sidebar.set_hidden_section_expanded(&project, is_expanded, cx);
    })
}

/// Replied once the worktrees and merges are read again; a second one meanwhile at once.
pub(super) fn fetch_project(id: &str, ask: WindowAsk, client: Client, cx: &mut App) {
    let project = match named_project(id, cx) {
        Ok(project) => project,
        Err(refusal) => return client.answer_window_request(ask, ControlReply::refused(refusal)),
    };
    let fetching = projects::fetch(project, cx);
    cx.spawn(async move |_| {
        let reply = match fetching.await {
            Ok(()) => ControlReply::done(),
            Err(FetchFailure::NoGit) => ControlReply::refused(ControlRefusal::GitNotFound {}),
            Err(FetchFailure::Failed { title, message }) => {
                ControlReply::refused(ControlRefusal::Alert { title, message })
            }
        };
        client.answer_window_request(ask, reply);
    })
    .detach();
}

pub(super) fn filter_sidebar(text: &str, cx: &mut App) -> ControlReply {
    in_sidebar(cx, |sidebar, window, cx| {
        sidebar.set_filter_text(text, window, cx);
    })
}

pub(super) fn list_sidebar(cx: &App) -> ControlReply {
    match main_window(cx).and_then(|handle| handle.read(cx).ok()) {
        Some(workspace) => json_reply(&workspace.sidebar().read(cx).record(cx)),
        None => no_window(),
    }
}

fn in_sidebar(
    cx: &mut App,
    work: impl FnOnce(&mut Sidebar, &mut Window, &mut Context<Sidebar>),
) -> ControlReply {
    let Some(handle) = main_window(cx) else {
        return no_window();
    };
    let worked = handle.update(cx, |workspace, window, cx| {
        let sidebar = workspace.sidebar().clone();
        sidebar.update(cx, |sidebar, cx| work(sidebar, window, cx));
    });
    match worked {
        Ok(()) => ControlReply::done(),
        Err(_) => no_window(),
    }
}

/// Answers once git has, with what the window's own Refresh says in an alert.
pub(super) fn refresh_project(id: String, ask: WindowAsk, client: Client, cx: &mut App) {
    let project = match named_project(&id, cx) {
        Ok(project) => project,
        Err(refusal) => return client.answer_window_request(ask, ControlReply::refused(refusal)),
    };
    let listing = list_again_on_request(project.clone(), cx);
    cx.spawn(async move |cx| {
        let refreshed = listing.await;
        let answer = cx.update(|cx| refresh_outcome(id, &project, refreshed, cx));
        client.answer_window_request(ask, reply(answer));
    })
    .detach();
}

fn refresh_outcome(
    id: String,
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
        Refreshed::HostAway => match stored.host.as_deref() {
            Some(host) => alert(
                t!("error-host-unreachable-title", host = host),
                unreachable_reason(Some(host), cx)
                    .unwrap_or_else(|| t!("error-host-not-connected")),
            ),
            None => alert(
                t!("error-something-went-wrong"),
                ClientError::Disconnected.to_string(),
            ),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use gpui::{TestAppContext, WindowHandle};
    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_daemon::control::control_id;
    use serde_json::{Value, json};

    use super::*;
    use crate::appearance::{Appearance, ui_font_family};
    use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
    use crate::theme::default_theme;
    use crate::window_requests::MainWindow;
    use crate::workspace::Workspace;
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
            let mut worktree = Worktree::new(Path::new(path), WIDGETS.into(), "abc".to_owned());
            worktree.branch = Some(branch);
            worktree
        });
        store.replace_worktrees(worktrees.to_vec(), Path::new(WIDGETS), &BTreeSet::new());
        store.set_hidden(Path::new(FEATURE), true);
        let mut cx = TestAppContext::single();
        let terminal_home = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            set_store_for_test(store, cx);
            crate::terminal::init_for_test(terminal_home.path(), cx);
            cx.set_global(Appearance {
                theme: default_theme(),
                metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
                ui_font_family: ui_font_family(cx),
            });
        });
        let window = cx.add_window(Workspace::new);
        cx.update(|cx| cx.set_global(MainWindow(window)));
        cx.run_until_parked();
        (folder, cx, window)
    }

    fn id(project: &str) -> String {
        control_id::project(project)
    }

    fn sidebar(cx: &mut TestAppContext) -> Value {
        cx.run_until_parked();
        let window = cx.update(|cx| main_window(cx)).unwrap();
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
        cx.update(|cx| set_expanded(&id(WIDGETS), true, cx));
        let shut = sidebar(&mut cx);
        let widgets = &shut["projects"][0];
        assert_eq!(widgets["id"], json!(id(WIDGETS)));
        assert_eq!(names(&widgets["worktrees"]), ["widgets"]);
        assert_eq!(widgets["hiddenWorktreeCount"], json!(1));
        assert_eq!(widgets["hiddenWorktrees"], json!([]));

        cx.update(|cx| set_hidden_section_expanded(&id(WIDGETS), true, cx));
        let open = sidebar(&mut cx);
        assert_eq!(names(&open["projects"][0]["hiddenWorktrees"]), ["feature"]);

        cx.update(|cx| set_expanded(&id(WIDGETS), false, cx));
        let collapsed = sidebar(&mut cx);
        assert_eq!(collapsed["projects"][0]["worktrees"], json!([]));
        assert_eq!(collapsed["projects"][0]["hiddenWorktrees"], json!([]));
    }

    #[test]
    fn a_hidden_row_is_refused_for_a_project_that_hides_no_worktree() {
        let (_folder, cx, _) = window();
        let answer = cx.update(|cx| set_hidden_section_expanded(&id(SITE), true, cx));
        let refusal = ControlRefusal::NoHiddenWorktrees { id: id(SITE) };
        assert_eq!(answer, ControlReply::refused(refusal));
    }

    #[test]
    fn a_filter_set_by_the_helper_narrows_the_list_without_taking_the_keyboard() {
        let (_folder, mut cx, window) = window();
        let focused_before = window
            .update(&mut cx, |_, window, cx| window.focused(cx))
            .unwrap();

        cx.update(|cx| filter_sidebar("site", cx));
        let listed = sidebar(&mut cx);
        assert_eq!(listed["filterText"], json!("site"));
        assert_eq!(names(&listed["projects"]), ["site"]);
        let focused = window
            .update(&mut cx, |_, window, cx| window.focused(cx))
            .unwrap();
        assert_eq!(focused, focused_before);

        cx.update(|cx| filter_sidebar("nothing like it", cx));
        assert!(sidebar(&mut cx)["emptyMessage"].is_string());

        cx.update(|cx| filter_sidebar("", cx));
        let cleared = sidebar(&mut cx);
        assert_eq!(cleared["filterText"], json!(""));
        assert_eq!(names(&cleared["projects"]), ["widgets", "site"]);
    }

    #[test]
    fn a_project_collapsed_under_the_filter_keeps_its_stored_chevron() {
        let (_folder, mut cx, _) = window();
        cx.update(|cx| {
            set_expanded(&id(WIDGETS), true, cx);
            filter_sidebar("widgets", cx)
        });
        cx.run_until_parked();

        cx.update(|cx| set_expanded(&id(WIDGETS), false, cx));
        let filtered = sidebar(&mut cx);
        assert_eq!(filtered["projects"][0]["isExpanded"], json!(false));

        cx.update(|cx| filter_sidebar("", cx));
        let cleared = sidebar(&mut cx);
        assert_eq!(cleared["projects"][0]["isExpanded"], json!(true));
    }

    #[test]
    fn a_project_moves_beside_another_but_not_itself_and_removing_takes_it_out() {
        let (_folder, mut cx, _) = window();
        let (widgets, site) = (id(WIDGETS), id(SITE));
        let beside_itself = cx.update(|cx| move_project(&site, ProjectPlacement::Above, &site, cx));
        let refusal = ControlRefusal::ProjectBesideItself { id: site.clone() };
        assert_eq!(beside_itself, ControlReply::refused(refusal));

        cx.update(|cx| move_project(&site, ProjectPlacement::Above, &widgets, cx));
        assert_eq!(names(&sidebar(&mut cx)["projects"]), ["site", "widgets"]);

        cx.update(|cx| remove_project(&site, false, cx));
        assert_eq!(names(&sidebar(&mut cx)["projects"]), ["widgets"]);
        let gone = cx.update(|cx| remove_project(&site, false, cx));
        let refusal = ControlRefusal::NoProject { id: site };
        assert_eq!(gone, ControlReply::refused(refusal));
    }

    #[test]
    fn a_refresh_of_a_project_git_cannot_read_is_refused_in_gits_words() {
        let (_folder, mut cx, _) = window();
        let project = ProjectId::from(WIDGETS);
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
}
