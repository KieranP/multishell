//! What git says of each worktree row, as its host's daemon watches and reports it. See
//! docs/design/worktrees/watching-and-status-reads.md.

mod badge;
mod git_counts;
mod heard_events;
mod known_state;
pub(crate) mod line_counts;
mod merged;
mod sent_orders;
mod service_order;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
mod watch_order;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::{App, AsyncApp, Global, Task};
use multishell_core::model::project::{HostName, Project, ProjectId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::{Client, GitWatchOrder};
use multishell_git::{DefaultBranch, FileMarks, MergeVerdict, WorktreeStatus};
use multishell_services::ServiceOrder;

pub(crate) use badge::{GitBadge, GitBadgeForm, status_summary, summary_unless_clean_and_in_sync};
pub(crate) use git_counts::{git_counts, git_counts_width};
use heard_events::{hear, keep_status};
pub(crate) use known_state::{
    DefaultBranchSearch, branch_tip_of, changes_since, default_branch_of, default_branch_search,
    detected_default_branch_of, file_marks_of, last_commit_of, last_commit_time_of, merge_state_of,
    merge_verdict_of, status_of, trunk_of,
};
pub(crate) use merged::{
    is_certainly_merged, merge_badge_applies, merged_summary, merged_tooltip, removal_note,
    shows_merged_badge,
};
use sent_orders::{follow_workspace, relist_while_unsettled, send_order};
#[cfg(test)]
pub(crate) use test_support::{
    default_branch_for_test, hear_branches_for_test, hear_default_branch_for_test,
    hear_events_for_test, hear_merge_for_test, hear_status_for_test, order_for_test,
};
pub(crate) use watch_order::status_counting;

use crate::app::log_error;
use crate::detail_cover::ShownCover;
use crate::files;
use crate::hosts::{Hosts, host_of_project};
use crate::projects::UnavailableProjects;
use crate::services::OpenedCiRuns;
use crate::shared_settings::SharedSettings;
use crate::sidebar::ListingState;
use crate::tabs::OpenPaneIds;
use crate::unlisted::forget_gone;
use crate::workspace::{WindowLooks, reads_as_in_front, worktree_in_view};
use crate::workspace_state::{WorkspaceState, saved_workspace};
use crate::worktrees::{WorktreeStages, is_being_written};

/// Each row the filter brings back is a git status run.
const FILTER_PAUSE: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(crate) struct GitState {
    statuses: HashMap<WorktreeId, WorktreeStatus>,
    branches: HashMap<ProjectId, ProjectBranches>,
    /// The last order each host's daemon was sent, `None` naming this machine.
    sent: HashMap<Option<HostName>, GitWatchOrder>,
    /// The last order the services were sent, of every host's projects.
    sent_to_services: Option<ServiceOrder>,
    /// What the sidebar lists besides the store, which decides the rows in view.
    sidebar_listing: ListingState,
    /// Ends in following the filter's new text, unless a key typed first replaces it.
    typing_pause: Option<Task<()>>,
    /// Lists a project again each minute while git is making a worktree in it
    /// or cannot read it.
    relisting: Option<Task<()>>,
}

impl Global for GitState {}

#[derive(Default)]
struct ProjectBranches {
    /// `None` until the first.
    scan: Option<KeptBranchScan>,
    merges: HashMap<String, MergeVerdict>,
}

/// What the app keeps of git's last scan of a project's branches.
struct KeptBranchScan {
    default_branch: Option<DefaultBranch>,
    /// With the override set aside, and without its remote.
    detected_default_branch: Option<String>,
    last_commits: HashMap<String, i64>,
    /// The commit each worktree's branch is at, by branch.
    tips: HashMap<String, String>,
}

/// Of each worktree git has read. Apart from `GitState`, whose every change
/// builds the board again: these move on each save of a changed file.
#[derive(Default)]
pub(crate) struct FileMarksRead(HashMap<WorktreeId, FileMarks>);

impl Global for FileMarksRead {}

impl GitState {
    fn branch_scan(&self, project: &ProjectId) -> Option<&KeptBranchScan> {
        self.branches.get(project)?.scan.as_ref()
    }
}

/// Hears the local daemon's watch. Sends the services and each host's daemon what to watch as the
/// workspace or the window's place in front changes.
pub(crate) fn start(cx: &mut App) {
    let Some(client) = Hosts::client(None, cx) else {
        return;
    };
    cx.set_global(GitState::default());
    hear(client.git_state_events(), cx);
    cx.observe_global::<WorkspaceState>(follow_workspace)
        .detach();
    cx.observe_global::<WindowLooks>(send_order).detach();
    cx.observe_global::<ShownCover>(send_order).detach();
    cx.observe_global::<OpenPaneIds>(send_order).detach();
    cx.observe_global::<SharedSettings>(send_order).detach();
    cx.observe_global::<WorktreeStages>(send_order).detach();
    cx.observe_global::<OpenedCiRuns>(send_order).detach();
    cx.observe_global::<UnavailableProjects>(relist_while_unsettled)
        .detach();
    follow_workspace(cx);
}

/// The filter, a chevron under it or a Hidden section changed what the
/// sidebar lists.
pub(crate) fn set_sidebar_listing(listing: &ListingState, cx: &mut App) {
    let Some(state) = cx.try_global::<GitState>() else {
        return;
    };
    if state.sidebar_listing.matched_text() == listing.matched_text() {
        if state.typing_pause.is_some() {
            cx.global_mut::<GitState>().typing_pause = None;
        }
        follow_sidebar_listing(listing.clone(), cx);
        return;
    }
    let listing = listing.clone();
    let pause = cx.spawn(async move |cx| {
        cx.background_executor().timer(FILTER_PAUSE).await;
        cx.update(|cx| follow_sidebar_listing(listing, cx));
    });
    cx.global_mut::<GitState>().typing_pause = Some(pause);
}

fn follow_sidebar_listing(listing: ListingState, cx: &mut App) {
    if cx.global::<GitState>().sidebar_listing != listing {
        cx.global_mut::<GitState>().sidebar_listing = listing;
        send_order(cx);
    }
}

/// A fresh connection to `host` has no order yet, and its events are heard
/// from it alone.
pub(crate) fn host_connected(host: &str, client: &Client, cx: &mut App) {
    if !cx.has_global::<GitState>() {
        return;
    }
    cx.global_mut::<GitState>()
        .sent
        .remove(&Some(host.to_owned()));
    hear(client.git_state_events(), cx);
    send_order(cx);
    read_open_files_again(host, cx);
}

/// No change made while the host was away was heard of, and a read the drop cut
/// off has failed.
fn read_open_files_again(host: &str, cx: &mut App) {
    let worktrees: Vec<WorktreeId> = saved_workspace(cx)
        .into_iter()
        .flat_map(|workspace| {
            let on_host = |it: &&Project| it.host.as_deref() == Some(host);
            let projects = workspace.projects.iter().filter(on_host);
            projects.flat_map(|project| workspace.worktrees_of(project.id()))
        })
        .map(|worktree| worktree.id().clone())
        .collect();
    for worktree in worktrees {
        files::hear_files_changed(files::FilesChanged::new(worktree, None), cx);
    }
}

/// Whether the services keep `page` of the worktree read, as they do the panel's
/// own while the app is in front.
pub(crate) fn keeps_page_read(worktree: &WorktreeId, page: ServicePage, cx: &App) -> bool {
    let is_shown = saved_workspace(cx).is_some_and(|it| shown_service_page(it) == Some(page));
    is_shown && reads_as_in_front(cx) && worktree_in_view(cx) == Some(worktree)
}

fn shown_service_page(workspace: &SavedWorkspace) -> Option<ServicePage> {
    let page = workspace.files_panel_mode.service_page();
    page.filter(|_| workspace.shows_files_panel)
}

pub(crate) fn forget_worktrees_but(is_listed: impl Fn(&WorktreeId) -> bool, cx: &mut App) {
    forget_gone(
        |read: &FileMarksRead| !read.0.keys().all(&is_listed),
        |read| read.0.retain(|worktree, _| is_listed(worktree)),
        cx,
    );
    forget_gone(
        |state: &GitState| !state.statuses.keys().all(&is_listed),
        |state| state.statuses.retain(|worktree, _| is_listed(worktree)),
        cx,
    );
}

pub(crate) fn forget_projects_but(is_listed: impl Fn(&ProjectId) -> bool, cx: &mut App) {
    forget_gone(
        |state: &GitState| !state.branches.keys().all(&is_listed),
        |state| state.branches.retain(|project, _| is_listed(project)),
        cx,
    );
}

/// Those the sidebar draws, and the selected one.
fn rows_in_view<'a>(
    workspace: &'a SavedWorkspace,
    listing: &ListingState,
) -> HashSet<&'a WorktreeId> {
    let shown = listing.shown_rows(workspace).into_iter();
    shown.chain(&workspace.selected_worktree_id).collect()
}

/// Reads its status now, past the pace, as `worktrees show` does; `false`
/// where git did not answer or the tree is being written.
pub(crate) async fn read_status_now(
    worktree: WorktreeId,
    client: Client,
    cx: &mut AsyncApp,
) -> bool {
    if cx.update(|cx| is_being_written(&worktree, cx)) {
        return false;
    }
    let Ok(Some(status)) = client.read_status(worktree.to_path_buf()).await else {
        return false;
    };
    cx.update(|cx| {
        if is_being_written(&worktree, cx) {
            return false;
        }
        if cx.has_global::<GitState>() && keep_status(worktree, status, cx) {
            cx.refresh_windows();
        }
        true
    })
}

/// Reads the status of each of the project's rows its daemon keeps read, past the pace and
/// behind another app too. Where one moved, the daemon sends it as an event.
pub(crate) async fn read_wanted_statuses(project: &ProjectId, client: &Client, cx: &mut AsyncApp) {
    let reads: Vec<Task<()>> = cx.update(|cx| {
        let wanted = wanted_rows(project, cx).into_iter();
        wanted
            .map(|worktree| {
                let client = client.clone();
                cx.spawn(async move |_| {
                    if let Err(error) = client.read_status(worktree.to_path_buf()).await {
                        log_error("reading a worktree's status", &error);
                    }
                })
            })
            .collect()
    });
    for read in reads {
        read.await;
    }
}

fn wanted_rows(project: &ProjectId, cx: &App) -> Vec<WorktreeId> {
    let order = host_of_project(project, cx).and_then(|host| {
        let state = cx.try_global::<GitState>()?;
        state.sent.get(&host.to_host_name())
    });
    let projects = order.into_iter().flat_map(|order| &order.projects);
    projects
        .filter(|it| it.folder == project.as_path())
        .flat_map(|it| &it.worktrees)
        .filter(|it| it.is_status_wanted())
        .map(|it| WorktreeId::new(&it.folder))
        .collect()
}
