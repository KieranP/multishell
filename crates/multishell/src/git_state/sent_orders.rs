//! What the daemons and the services are told to watch, sent again as it changes. See
//! docs/design/worktrees/watching-and-status-reads.md.

use std::collections::HashSet;
use std::time::Duration;

use gpui::App;
use multishell_core::model::project::{HostName, ProjectId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{Client, GitWatchOrder};

use super::GitState;
use super::service_order::service_order;
use super::watch_order::{ProjectOrders, mark_written, ordered_hosts, shows_files_of, watch_order};
use crate::files_panel::saved_page;
use crate::hosts::Hosts;
use crate::shared_settings::project_in_force;
use crate::tabs::OpenPaneIds;
use crate::workspace::{is_window_visible, reads_as_in_front, worktree_in_view};
use crate::workspace_state::saved_workspace;
use crate::worktrees::{self, is_being_written};
use crate::{agents, projects, services};

/// Time passing ends a dead add's hold, and changes no record a watch compares.
const RELIST_INTERVAL: Duration = Duration::from_secs(60);

pub(super) fn follow_workspace(cx: &mut App) {
    send_order(cx);
    relist_while_unsettled(cx);
}

/// Those with a worktree git is still making, and those git could not read,
/// whose repair raises no event.
fn unsettled_projects(cx: &App) -> HashSet<ProjectId> {
    saved_workspace(cx)
        .into_iter()
        .flat_map(|workspace| &workspace.worktrees)
        .filter(|it| it.is_initializing)
        .map(|it| it.project_id.clone())
        .chain(projects::unreadable_projects(cx))
        .collect()
}

pub(super) fn relist_while_unsettled(cx: &mut App) {
    if !cx.has_global::<GitState>() {
        return;
    }
    let is_any_unsettled = !unsettled_projects(cx).is_empty();
    if is_any_unsettled == cx.global::<GitState>().relisting.is_some() {
        return;
    }
    let relisting = is_any_unsettled.then(|| {
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(RELIST_INTERVAL).await;
                cx.update(|cx| {
                    for project in unsettled_projects(cx) {
                        worktrees::refresh_project(project, cx).detach();
                    }
                });
            }
        })
    });
    cx.global_mut::<GitState>().relisting = relisting;
}

/// Those with a card there, as a saved pane not yet open has none.
fn worktrees_on_board<'a>(workspace: &'a SavedWorkspace, cx: &App) -> HashSet<&'a WorktreeId> {
    if !agents::is_board_shown(cx) {
        return HashSet::new();
    }
    let open = workspace
        .sessions
        .iter()
        .filter(|it| OpenPaneIds::holds(it.id, cx));
    open.map(|it| &it.worktree_id).collect()
}

/// The services hear of a project before the scan its daemon's order begins.
pub(super) fn send_order(cx: &mut App) {
    send_service_order(cx);
    let (Some(state), Some(workspace)) = (cx.try_global::<GitState>(), saved_workspace(cx)) else {
        return;
    };
    let is_frontmost = reads_as_in_front(cx);
    let in_view = worktree_in_view(cx);
    let on_board = worktrees_on_board(workspace, cx);
    let page = workspace.shows_files_panel.then(|| saved_page(cx));
    let is_read_behind =
        is_window_visible(cx) && in_view.is_some_and(|it| shows_files_of(workspace, it, page));
    let orders: Vec<(Option<HostName>, Client, GitWatchOrder)> =
        ordered_hosts(workspace, state.sent.keys())
            .into_iter()
            .filter_map(|host| {
                let client = Hosts::client(host.as_deref(), cx)?;
                let mut order = watch_order(
                    workspace,
                    host.as_deref(),
                    is_frontmost,
                    &state.sidebar_listing,
                    &on_board,
                    &|project| {
                        let in_force = project_in_force(project, cx);
                        ProjectOrders::of(&in_force, &workspace.worktree_defaults, client.home())
                    },
                );
                mark_written(&mut order, |folder| {
                    is_being_written(&WorktreeId::new(folder), cx)
                });
                let mut watched = order.projects.iter().flat_map(|it| &it.worktrees);
                order.read_behind = in_view
                    .filter(|id| is_read_behind && watched.any(|it| it.folder == id.as_path()))
                    .map(|id| id.to_path_buf());
                (state.sent.get(&host) != Some(&order)).then_some((host, client, order))
            })
            .collect();
    for (host, client, order) in orders {
        client.watch_git(order.clone());
        cx.global_mut::<GitState>().sent.insert(host, order);
    }
}

fn send_service_order(cx: &mut App) {
    let (Some(state), Some(workspace)) = (cx.try_global::<GitState>(), saved_workspace(cx)) else {
        return;
    };
    let order = service_order(
        workspace,
        reads_as_in_front(cx),
        &state.sidebar_listing,
        worktree_in_view(cx),
        services::opened_ci_runs(cx),
    );
    if state.sent_to_services.as_ref() == Some(&order) {
        return;
    }
    if let Some(services) = services::connection(cx) {
        services.order(order.clone());
        cx.global_mut::<GitState>().sent_to_services = Some(order);
    }
}
