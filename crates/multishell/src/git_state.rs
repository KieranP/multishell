//! What git says of each worktree row, as its host's daemon watches and reports it. See
//! docs/design/worktrees/watching-and-status-reads.md.

mod badge;
pub(crate) mod line_counts;
mod service_order;
mod watch_order;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};

use gpui::{App, AsyncApp, Global, Task};
use multishell_core::model::project::{HostName, Project, ProjectId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::{Client, GitStateEvent, GitWatchOrder};
use multishell_git::{
    DefaultBranch, FileMarks, MergeEvidence, MergeState, MergeVerdict, WorktreeStatus,
};
use multishell_services::ServiceOrder;
use tokio::sync::mpsc::UnboundedReceiver;

pub(crate) use badge::{
    GitBadge, GitBadgeForm, GitBadgePart, RowBadgeFit, is_certainly_merged, line_count_words,
    merge_badge_applies, merged_summary, merged_tooltip, removal_note, row_badge_fit,
    shows_merged_badge, status_summary,
};

use service_order::service_order;
use watch_order::{ProjectOrders, mark_written, ordered_hosts, shows_files_of, watch_order};

use crate::agents;
use crate::app::log_error;
use crate::detail_cover::ShownCover;
use crate::files;
use crate::files_panel::saved_page;
use crate::hosts::{Hosts, host_of_project};
use crate::projects::{self, MissingProjects};
use crate::services::{self, OpenedCiRuns};
use crate::shared_settings::{self, SharedSettings, project_in_force};
use crate::sidebar::ListingState;
use crate::workspace::worktree_in_view;
use crate::workspace_state::{WorkspaceState, is_worktree_listed, saved_workspace};
use crate::worktrees::{self, WorktreeStages, is_being_made, is_being_written};

/// Time passing ends a dead add's hold, and changes no record a watch compares.
const RELIST_INTERVAL: Duration = Duration::from_secs(60);
/// Each row the filter brings back is a git status run.
const FILTER_PAUSE: Duration = Duration::from_millis(250);
/// A project's statuses land one read at a time, and each draws the whole window.
const STATUS_GATHERING: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(crate) struct GitState {
    statuses: HashMap<WorktreeId, WorktreeStatus>,
    branches: HashMap<ProjectId, ProjectBranches>,
    is_frontmost: bool,
    /// The workspace window is on screen, another app's in front of it or not.
    is_window_visible: bool,
    /// A shot or a script driving the helper reads as a window in front.
    is_always_frontmost: bool,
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
    scan: Option<BranchScan>,
    merges: HashMap<String, MergeVerdict>,
}

/// What git's last scan of a project's branches found.
struct BranchScan {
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
    fn reads_as_frontmost(&self) -> bool {
        self.is_frontmost || self.is_always_frontmost
    }

    fn branch_scan(&self, project: &ProjectId) -> Option<&BranchScan> {
        self.branches.get(project)?.scan.as_ref()
    }
}

/// Hears the local daemon's watch and the services. Sends them and each host's
/// daemon what to watch as the workspace or the window's place in front changes.
pub(crate) fn start(is_always_frontmost: bool, cx: &mut App) {
    let Some(client) = Hosts::client(None, cx) else {
        return;
    };
    cx.set_global(GitState {
        is_always_frontmost,
        ..GitState::default()
    });
    hear(client.git_state_events(), cx);
    services::hear_events(cx);
    cx.observe_global::<WorkspaceState>(follow_workspace)
        .detach();
    cx.observe_global::<ShownCover>(send_order).detach();
    cx.observe_global::<SharedSettings>(send_order).detach();
    cx.observe_global::<WorktreeStages>(send_order).detach();
    cx.observe_global::<OpenedCiRuns>(send_order).detach();
    cx.observe_global::<MissingProjects>(relist_while_unsettled)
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
        let paths = None;
        files::hear_files_changed(files::FilesChanged { worktree, paths }, cx);
    }
}

/// Whether a window of the app, Settings too, is the one in front, and whether
/// the workspace window is on screen.
pub(crate) fn set_window_looks(is_frontmost: bool, is_window_visible: bool, cx: &mut App) {
    if let Some(state) = cx.try_global::<GitState>()
        && (state.is_frontmost, state.is_window_visible) != (is_frontmost, is_window_visible)
    {
        let state = cx.global_mut::<GitState>();
        state.is_frontmost = is_frontmost;
        state.is_window_visible = is_window_visible;
        send_order(cx);
    }
}

/// Whether the tabs shown in the workspace window read their files: not while it
/// is covered or minimized, unless a shot or a script drives it unseen.
pub(crate) fn reads_shown_tabs(cx: &App) -> bool {
    cx.try_global::<GitState>()
        .is_none_or(|state| state.is_window_visible || state.is_always_frontmost)
}

/// Whether the services keep `page` of the worktree read, as they do the panel's
/// own while the app is in front.
pub(crate) fn keeps_page_read(worktree: &WorktreeId, page: ServicePage, cx: &App) -> bool {
    let is_shown = saved_workspace(cx).is_some_and(|it| shown_page(it) == Some(page));
    let state = cx.try_global::<GitState>();
    is_shown
        && state.is_some_and(GitState::reads_as_frontmost)
        && worktree_in_view(cx) == Some(worktree)
}

fn shown_page(workspace: &SavedWorkspace) -> Option<ServicePage> {
    let page = workspace.files_panel_mode.service_page();
    page.filter(|_| workspace.shows_files_panel)
}

fn hear(mut events: UnboundedReceiver<GitStateEvent>, cx: &mut App) {
    cx.spawn(async move |cx| {
        while let Some(event) = events.recv().await {
            let mut arrived = vec![event];
            while !arrived.is_empty() {
                let may_be_one_of_many = arrived.iter().any(|it| status_worktree(it).is_some());
                cx.update(|cx| {
                    for event in arrived {
                        // Its worktree may have gone from the list while it was held.
                        if status_worktree(&event).is_none_or(|it| is_worktree_listed(&it, cx)) {
                            take_event(event, cx);
                        }
                    }
                });
                arrived = match may_be_one_of_many {
                    true => gathered(&mut events, cx).await,
                    false => Vec::new(),
                };
            }
        }
    })
    .detach();
}

/// The statuses that come within a moment, for one redraw, and with them the
/// first event of another kind, which waits for no more.
async fn gathered(
    events: &mut UnboundedReceiver<GitStateEvent>,
    cx: &mut AsyncApp,
) -> Vec<GitStateEvent> {
    let mut gathered = Vec::new();
    let mut moment = cx.background_executor().timer(STATUS_GATHERING);
    loop {
        let event = tokio::select! {
            event = events.recv() => event,
            () = &mut moment => None,
        };
        let Some(event) = event else {
            return gathered;
        };
        let status_worktree = status_worktree(&event);
        let ends_the_wait = status_worktree.is_none();
        // Asked as it comes too: a writing that ends within the moment would let it through.
        let is_amid_a_writing =
            status_worktree.is_some_and(|it| cx.update(|cx| is_being_written(&it, cx)));
        if !is_amid_a_writing {
            gathered.push(event);
        }
        if ends_the_wait {
            return gathered;
        }
    }
}

/// The worktree a status is of; `None` for any other event.
fn status_worktree(event: &GitStateEvent) -> Option<WorktreeId> {
    match event {
        GitStateEvent::Status { worktree, .. } => Some(WorktreeId::new(worktree)),
        _ => None,
    }
}

fn take_event(event: GitStateEvent, cx: &mut App) {
    if !cx.has_global::<GitState>() {
        return;
    }
    match event {
        GitStateEvent::Status { worktree, status } => {
            let worktree = WorktreeId::new(&worktree);
            // Read before the writing began or amid it; the order that follows
            // its end asks again.
            if is_being_written(&worktree, cx) || !keep_status(worktree, status, cx) {
                return;
            }
        }
        GitStateEvent::Branches {
            project,
            default_branch,
            detected_default_branch,
            last_commits,
            tips,
        } => {
            let branches = &mut cx.global_mut::<GitState>().branches;
            branches.entry(ProjectId::new(&project)).or_default().scan = Some(BranchScan {
                default_branch,
                detected_default_branch,
                last_commits,
                tips,
            });
        }
        GitStateEvent::Merges { project, verdicts } => {
            let branches = &mut cx.global_mut::<GitState>().branches;
            branches.entry(ProjectId::new(&project)).or_default().merges = verdicts;
        }
        GitStateEvent::ProjectPresence {
            project,
            is_missing,
        } => {
            let project = ProjectId::new(&project);
            let came_back = projects::set_missing(&project, is_missing, cx);
            if came_back {
                worktrees::refresh_project(project, cx).detach();
            }
        }
        GitStateEvent::SharedSettings { project, reading } => {
            shared_settings::hear_reading(ProjectId::new(&project), reading, cx);
        }
        // The services say what it changed, once they have read.
        GitStateEvent::ServiceBranches {
            project,
            branches,
            follows_fetch,
        } => {
            if let Some(services) = Hosts::services(cx) {
                services.scanned(project, branches, follows_fetch);
            }
            return;
        }
        GitStateEvent::WorktreesChanged { project } => {
            worktrees::refresh_project(ProjectId::new(&project), cx).detach();
        }
        // File tabs redraw themselves; the rest of the window has nothing new.
        GitStateEvent::FilesChanged { worktree, paths } => {
            let worktree = WorktreeId::new(&worktree);
            files::hear_files_changed(files::FilesChanged { worktree, paths }, cx);
            return;
        }
    }
    cx.refresh_windows();
}

/// Whether the status moved, its marks aside, so the window draws it again.
fn keep_status(worktree: WorktreeId, mut status: WorktreeStatus, cx: &mut App) -> bool {
    let marks = std::mem::take(&mut status.marks);
    if file_marks_of(&worktree, cx) != Some(marks) {
        let read = cx.default_global::<FileMarksRead>();
        read.0.insert(worktree.clone(), marks);
    }
    let is_moved = status_of(&worktree, cx) != Some(&status);
    if is_moved {
        let state = cx.global_mut::<GitState>();
        state.statuses.insert(worktree, status);
    }
    is_moved
}

fn follow_workspace(cx: &mut App) {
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

fn relist_while_unsettled(cx: &mut App) {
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

pub(crate) fn forget_worktrees_but(is_listed: impl Fn(&WorktreeId) -> bool, cx: &mut App) {
    let is_any_gone = cx
        .try_global::<FileMarksRead>()
        .is_some_and(|read| read.0.keys().any(|it| !is_listed(it)));
    if is_any_gone {
        let read = cx.global_mut::<FileMarksRead>();
        read.0.retain(|worktree, _| is_listed(worktree));
    }
    if cx.has_global::<GitState>() {
        let statuses = &mut cx.global_mut::<GitState>().statuses;
        statuses.retain(|worktree, _| is_listed(worktree));
    }
}

pub(crate) fn forget_projects_but(is_listed: impl Fn(&ProjectId) -> bool, cx: &mut App) {
    if cx.has_global::<GitState>() {
        let branches = &mut cx.global_mut::<GitState>().branches;
        branches.retain(|project, _| is_listed(project));
    }
}

/// The services hear of a project before the scan its daemon's order begins.
fn send_order(cx: &mut App) {
    send_service_order(cx);
    let (Some(state), Some(workspace)) = (cx.try_global::<GitState>(), saved_workspace(cx)) else {
        return;
    };
    let is_frontmost = state.reads_as_frontmost();
    let in_view = worktree_in_view(cx);
    let page = workspace.shows_files_panel.then(|| saved_page(cx));
    let is_read_behind =
        state.is_window_visible && in_view.is_some_and(|it| shows_files_of(workspace, it, page));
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
                    agents::is_board_shown(cx),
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
        state.reads_as_frontmost(),
        &state.sidebar_listing,
        worktree_in_view(cx),
        services::opened_ci_runs(cx),
    );
    if state.sent_to_services.as_ref() == Some(&order) {
        return;
    }
    if let Some(services) = Hosts::services(cx) {
        services.order(order.clone());
        cx.global_mut::<GitState>().sent_to_services = Some(order);
    }
}

/// Those the sidebar draws, and the selected one.
fn rows_in_view<'a>(
    workspace: &'a SavedWorkspace,
    listing: &ListingState,
) -> HashSet<&'a WorktreeId> {
    let shown = listing.shown_rows(workspace).into_iter();
    shown.chain(&workspace.selected_worktree_id).collect()
}

/// Its last status, `None` until git has answered.
pub(crate) fn status_of<'a>(worktree: &WorktreeId, cx: &'a App) -> Option<&'a WorktreeStatus> {
    cx.try_global::<GitState>()?.statuses.get(worktree)
}

/// What moves as its files do, `None` until git has answered.
pub(crate) fn file_marks_of(worktree: &WorktreeId, cx: &App) -> Option<FileMarks> {
    cx.try_global::<FileMarksRead>()?.0.get(worktree).copied()
}

/// The project's default branch as git's scan resolved it, the setting
/// included; `None` until the first scan, when main and master stand in.
pub(crate) fn trunk_of<'a>(project: &ProjectId, cx: &'a App) -> Option<&'a str> {
    Some(&default_branch_of(project, cx)?.name_without_remote)
}

/// The base the project's merges are measured against; `None` until a scan finds one.
pub(crate) fn default_branch_of<'a>(project: &ProjectId, cx: &'a App) -> Option<&'a DefaultBranch> {
    let scan = cx.try_global::<GitState>()?.branch_scan(project)?;
    scan.default_branch.as_ref()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefaultBranchSearch<'a> {
    Looking,
    NoneFound,
    Found(&'a DefaultBranch),
}

/// A project whose folder is gone is never scanned, and what its last scan
/// found may be there no longer.
pub(crate) fn default_branch_search<'a>(
    project: &ProjectId,
    cx: &'a App,
) -> DefaultBranchSearch<'a> {
    if projects::is_missing(project, cx) {
        return DefaultBranchSearch::NoneFound;
    }
    let scanned = cx
        .try_global::<GitState>()
        .and_then(|state| state.branch_scan(project))
        .map(|scan| &scan.default_branch);
    match scanned {
        Some(Some(branch)) => DefaultBranchSearch::Found(branch),
        Some(None) => DefaultBranchSearch::NoneFound,
        None => DefaultBranchSearch::Looking,
    }
}

/// What detection alone found, whatever the override names; `None` once the
/// project's folder is gone, as for `default_branch_search`.
pub(crate) fn detected_default_branch_of<'a>(project: &ProjectId, cx: &'a App) -> Option<&'a str> {
    if projects::is_missing(project, cx) {
        return None;
    }
    let scan = cx.try_global::<GitState>()?.branch_scan(project)?;
    scan.detected_default_branch.as_deref()
}

/// Its verdict, for a worktree the badge could ever apply to. git's own proof
/// stands; a merged pull request is proof where git has none.
pub(crate) fn merge_state_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<Cow<'a, MergeState>> {
    let by_git = merge_verdict_of(worktree, cx).map(|it| &it.state);
    if is_certainly_merged(by_git) {
        return by_git.map(Cow::Borrowed);
    }
    let landed = services::landed_pull_request(worktree, cx);
    match landed.zip(default_branch_of(&worktree.project_id, cx)) {
        // Named as git names it, `origin/main`, not the host's `main`.
        Some((pull_request, trunk)) => Some(Cow::Owned(MergeState::Merged {
            evidence: MergeEvidence::PullRequest {
                number: pull_request.number,
            },
            into: trunk.short_name.clone(),
        })),
        None => by_git.map(Cow::Borrowed),
    }
}

/// git's own, whatever its branch or base has moved to since.
pub(crate) fn merge_verdict_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a MergeVerdict> {
    if is_being_made(worktree, cx)
        || !merge_badge_applies(worktree, trunk_of(&worktree.project_id, cx))
    {
        return None;
    }
    cx.try_global::<GitState>()?
        .branches
        .get(&worktree.project_id)?
        .merges
        .get(worktree.branch.as_ref()?)
}

/// Where its branch is now, which its listed `HEAD` says only at the next listing.
pub(crate) fn branch_tip_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a str> {
    let state = cx.try_global::<GitState>()?;
    let scan = state.branch_scan(&worktree.project_id)?;
    Some(scan.tips.get(worktree.branch.as_ref()?)?)
}

/// Seconds since the epoch of its branch's last commit.
pub(crate) fn last_commit_of(worktree: &Worktree, cx: &App) -> Option<i64> {
    let state = cx.try_global::<GitState>()?;
    let scan = state.branch_scan(&worktree.project_id)?;
    scan.last_commits.get(worktree.branch.as_ref()?).copied()
}

/// When its branch was last committed to, for the last-commit sort orders.
pub(crate) fn last_commit_time_of(worktree: &Worktree, cx: &App) -> Option<SystemTime> {
    let seconds = u64::try_from(last_commit_of(worktree, cx)?).ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
}

/// Reads its status now, past the pace, as `worktrees show` does; `false`
/// where git did not answer or the tree is being written.
pub(crate) async fn read_status_now(
    worktree: WorktreeId,
    client: Client,
    cx: &mut gpui::AsyncApp,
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
        state.sent.get(&host.remote_name().map(str::to_owned))
    });
    let projects = order.into_iter().flat_map(|order| &order.projects);
    projects
        .filter(|it| it.folder == project.as_path())
        .flat_map(|it| &it.worktrees)
        .filter(|it| it.is_status_wanted())
        .map(|it| WorktreeId::new(&it.folder))
        .collect()
}

#[cfg(test)]
pub(crate) fn set_frontmost_for_test(is_frontmost: bool, cx: &mut App) {
    cx.default_global::<GitState>().is_frontmost = is_frontmost;
}

#[cfg(test)]
pub(crate) fn order_for_test(cx: &App) -> &GitWatchOrder {
    &cx.global::<GitState>().sent[&None]
}

#[cfg(test)]
pub(crate) fn hear_status_for_test(worktree: WorktreeId, status: WorktreeStatus, cx: &mut App) {
    if !cx.has_global::<GitState>() {
        cx.set_global(GitState::default());
    }
    take_event(
        GitStateEvent::Status {
            worktree: worktree.to_path_buf(),
            status,
        },
        cx,
    );
}

/// Events as a daemon sends them, from now on.
#[cfg(test)]
pub(crate) fn hear_events_for_test(events: UnboundedReceiver<GitStateEvent>, cx: &mut App) {
    cx.default_global::<GitState>();
    hear(events, cx);
}

/// `short_name` as git prints it: `origin/main`, or `main` where no remote holds it.
#[cfg(test)]
pub(crate) fn default_branch_for_test(short_name: &str) -> DefaultBranch {
    let (folder, name_without_remote) = match short_name.split_once('/') {
        Some((_, branch)) => ("remotes", branch),
        None => ("heads", short_name),
    };
    DefaultBranch {
        short_name: short_name.to_owned(),
        name_without_remote: name_without_remote.to_owned(),
        tip: format!("tip-of-{short_name}"),
        full_name: format!("refs/{folder}/{short_name}"),
    }
}

#[cfg(test)]
pub(crate) fn hear_merge_for_test(worktree: &Worktree, state: MergeState, cx: &mut App) {
    let branch_tip = branch_tip_of(worktree, cx).unwrap_or_default().to_owned();
    cx.default_global::<GitState>();
    let verdict = MergeVerdict { state, branch_tip };
    let event = GitStateEvent::Merges {
        project: worktree.project_id.to_path_buf(),
        verdicts: worktree
            .branch
            .clone()
            .map(|it| (it, verdict))
            .into_iter()
            .collect(),
    };
    take_event(event, cx);
}

#[cfg(test)]
pub(crate) fn hear_default_branch_for_test(
    project: ProjectId,
    default_branch: Option<DefaultBranch>,
    cx: &mut App,
) {
    hear_branches_for_test(project, default_branch, &[], cx);
}

#[cfg(test)]
pub(crate) fn hear_branches_for_test(
    project: ProjectId,
    default_branch: Option<DefaultBranch>,
    tips: &[(&str, &str)],
    cx: &mut App,
) {
    cx.default_global::<GitState>();
    let event = GitStateEvent::Branches {
        project: project.to_path_buf(),
        detected_default_branch: default_branch
            .as_ref()
            .map(|it| it.name_without_remote.clone()),
        default_branch,
        last_commits: HashMap::new(),
        tips: tips
            .iter()
            .map(|(branch, tip)| ((*branch).to_owned(), (*tip).to_owned()))
            .collect(),
    };
    take_event(event, cx);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::project::Project;

    use super::*;
    use crate::unlisted::forget_unlisted;

    pub(super) fn worktree(folder: &str, project: &Project, is_primary: bool) -> Worktree {
        let mut worktree = Worktree::new(Path::new(folder), project.id().clone(), "a".to_owned());
        worktree.is_primary = is_primary;
        worktree.branch = Some(folder.rsplit('/').next().unwrap().to_owned());
        worktree
    }

    #[test]
    fn a_worktree_made_again_in_a_removed_ones_folder_has_no_status_until_read() {
        use multishell_core::store::{StateFile, WorkspaceStore};
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let project = &ProjectId::new("/code/widgets");
        let main = Worktree::new(project, project.clone(), "main".to_owned());
        let feature = Worktree::new(
            Path::new("/code/widgets-feat"),
            project.clone(),
            "feat".to_owned(),
        );
        store.add_project(project, None);
        let none = std::collections::BTreeSet::new();
        store.replace_worktrees(vec![main.clone(), feature.clone()], project, &none);
        let cx = gpui::TestAppContext::single();
        let status = WorktreeStatus {
            insertions: 3,
            ..Default::default()
        };
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            hear_status_for_test(feature.id().clone(), status, cx);
        });

        cx.update(|cx| {
            crate::workspace_state::change(cx, |store| {
                store.replace_worktrees(vec![main.clone()], project, &none)
            });
            forget_unlisted(cx);
            crate::workspace_state::change(cx, |store| {
                store.replace_worktrees(vec![main.clone(), feature.clone()], project, &none)
            });
            forget_unlisted(cx);
        });

        let status = cx.update(|cx| status_of(feature.id(), cx).cloned());
        assert_eq!(status, None);
    }

    #[test]
    fn a_merged_pull_request_is_proof_where_git_has_none_and_gits_own_proof_stands() {
        use multishell_services::{BranchServices, PullRequestState};

        let project = Project::new(Path::new("/code/widgets"));
        let feat = worktree("/code/feat", &project, false);
        let pull_request = services::samples::pull_request(1234, PullRequestState::Merged);
        let at_its_head = BranchServices {
            local_tip: Some(pull_request.head_commit.clone()),
            pull_request: Some(pull_request),
            ..BranchServices::default()
        };
        let moved_on = BranchServices {
            local_tip: Some("def5678".to_owned()),
            ..at_its_head.clone()
        };
        let trunk = default_branch_for_test("origin/main");
        let merged_by = |evidence| MergeState::Merged {
            evidence,
            into: "origin/main".to_owned(),
        };
        let by_pull_request = merged_by(MergeEvidence::PullRequest { number: 1234 });
        let squashed = merged_by(MergeEvidence::UpstreamGone);
        let rebased = merged_by(MergeEvidence::PatchEquivalent);
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            let stands = |cx: &App| merge_state_of(&feat, cx).map(Cow::into_owned);
            hear_default_branch_for_test(project.id().clone(), Some(trunk), cx);
            services::hear_branch_for_test(&feat, at_its_head, cx);
            assert_eq!(stands(cx), Some(by_pull_request.clone()));
            for unproven in [MergeState::Unmerged, squashed.clone()] {
                hear_merge_for_test(&feat, unproven, cx);
                assert_eq!(stands(cx), Some(by_pull_request.clone()));
            }
            hear_merge_for_test(&feat, rebased.clone(), cx);
            assert_eq!(stands(cx), Some(rebased));

            services::hear_branch_for_test(&feat, moved_on, cx);
            hear_merge_for_test(&feat, squashed.clone(), cx);
            assert_eq!(stands(cx), Some(squashed));
        });
    }

    #[test]
    fn a_worktree_still_being_made_has_no_verdict_and_one_being_removed_keeps_its_own() {
        use crate::worktrees::{Stage, begin_stage_for_test, dismiss_stage_for_test};

        let project = Project::new(Path::new("/code/widgets"));
        let mut feat = worktree("/code/feat", &project, false);
        let merged = MergeState::Merged {
            evidence: MergeEvidence::Ancestor,
            into: "main".to_owned(),
        };
        let trunk = default_branch_for_test("main");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            hear_default_branch_for_test(project.id().clone(), Some(trunk), cx);
            hear_merge_for_test(&feat, merged.clone(), cx);
            let state =
                |worktree: &Worktree, cx: &App| merge_state_of(worktree, cx).map(Cow::into_owned);
            assert_eq!(state(&feat, cx), Some(merged.clone()));

            feat.is_initializing = true;
            assert_eq!(state(&feat, cx), None);
            feat.is_initializing = false;

            for (stage, expected) in [
                (Stage::AddingWorktree, None),
                (Stage::PostCreateHook, None),
                (Stage::PreDeleteHook, Some(merged.clone())),
            ] {
                begin_stage_for_test(feat.id(), project.id(), "feat", stage, cx);
                assert_eq!(state(&feat, cx), expected, "{stage:?}");
                dismiss_stage_for_test(feat.id(), cx);
            }
        });
    }

    #[test]
    fn merges_are_measured_against_the_branch_the_repositorys_file_names_once_it_is_read() {
        use multishell_core::store::{StateFile, WorkspaceStore};
        use multishell_daemon::SharedSettingsReading;

        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let project = folder.path().join("widgets");
        store.add_project(&project, None);
        let cx = gpui::TestAppContext::single();
        let ordered = || {
            cx.update(|cx| {
                cx.global::<GitState>().sent[&None].projects[0]
                    .default_branch_override
                    .clone()
            })
        };
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            Hosts::start_for_test(cx);
            start(false, cx);
        });
        assert_eq!(ordered(), None);

        cx.update(|cx| {
            let reading = SharedSettingsReading::File {
                text: r#"{ "defaultBranch": "develop" }"#.to_owned(),
                confined_paths: Default::default(),
            };
            shared_settings::hear_reading(ProjectId::new(&project), reading, cx);
        });

        assert_eq!(ordered().as_deref(), Some("develop"));
    }

    #[test]
    fn a_host_that_is_back_has_every_file_open_from_it_read_again() {
        use std::cell::RefCell;
        use std::rc::Rc;

        use multishell_core::store::{StateFile, WorkspaceStore};

        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        for (project, host) in [("/code/here", None), ("/code/there", Some("box"))] {
            let project = ProjectId::new(project);
            store.add_project(&project, host);
            let worktree = Worktree::new(&project, project.clone(), "abc".to_owned());
            store.replace_worktrees(vec![worktree], &project, &Default::default());
        }
        let changed = Rc::new(RefCell::new(Vec::new()));
        let heard = changed.clone();
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            Hosts::start_for_test(cx);
            start(false, cx);
            let hub = files::file_changes(cx);
            cx.subscribe(&hub, move |_, change: &files::FilesChanged, _| {
                heard
                    .borrow_mut()
                    .push((change.worktree.clone(), change.paths.clone()));
            })
            .detach();
        });

        cx.update(|cx| {
            let client = Hosts::client(None, cx).unwrap();
            host_connected("box", &client, cx);
        });

        assert_eq!(*changed.borrow(), [(WorktreeId::new("/code/there"), None)]);
    }

    #[test]
    fn the_services_are_told_of_each_earlier_run_as_it_is_opened_and_closed() {
        use multishell_core::store::{StateFile, WorkspaceStore};

        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let project = folder.path().join("widgets");
        store.add_project(&project, None);
        let worktree = Worktree::new(&project, ProjectId::new(&project), "abc".to_owned());
        store.replace_worktrees(
            vec![worktree],
            &ProjectId::new(&project),
            &Default::default(),
        );
        store.select_worktree(Some(&WorktreeId::new(&project)));
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            Hosts::start_for_test(cx);
            start(false, cx);
        });
        let told_after = |change: &dyn Fn(&mut App)| {
            cx.update(|cx| change(cx));
            cx.update(|cx| {
                let order = cx.global::<GitState>().sent_to_services.clone();
                order.unwrap().panel.unwrap().opened_runs
            })
        };
        let toggle =
            |run: &'static str| move |cx: &mut App| services::toggle_opened_ci_run(run, cx);

        assert_eq!(told_after(&|_| {}), Vec::<String>::new());
        assert_eq!(told_after(&toggle("r2")), ["r2"]);
        assert_eq!(told_after(&toggle("r1")), ["r1", "r2"]);
        assert_eq!(told_after(&toggle("r2")), ["r1"]);
        assert_eq!(told_after(&services::close_ci_runs), Vec::<String>::new());
    }

    #[test]
    fn a_status_whose_counts_stand_redraws_nothing_but_tells_the_panel_its_files_moved() {
        let worktree = WorktreeId::new("/code/widgets");
        let marked = |listing| WorktreeStatus {
            untracked: 1,
            marks: FileMarks {
                listing,
                contents: 0,
            },
            ..WorktreeStatus::default()
        };
        let cx = gpui::TestAppContext::single();
        let told = std::rc::Rc::new(std::cell::Cell::new(0));
        cx.update(|cx| {
            hear_status_for_test(worktree.clone(), marked(1), cx);
            let told = told.clone();
            cx.observe_global::<GitState>(move |_| told.set(told.get() + 1))
                .detach();
        });

        cx.update(|cx| hear_status_for_test(worktree.clone(), marked(2), cx));

        let marks = cx.update(|cx| file_marks_of(&worktree, cx));
        assert_eq!(marks.map(|it| it.listing), Some(2));
        assert_eq!(told.get(), 0);
    }

    #[test]
    fn a_row_takes_no_status_while_its_tree_is_written_and_is_asked_of_again_after() {
        use crate::worktrees::{Stage, StageFailure, begin_stage_for_test, fail_stage_for_test};
        use multishell_core::store::{StateFile, WorkspaceStore};
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let project = ProjectId::new("/code/widgets");
        let removed = WorktreeId::new("/code/widgets-old");
        let added = WorktreeId::new("/code/widgets-new");
        let mut adding = Worktree::new(&added, project.clone(), "new".to_owned());
        adding.is_initializing = true;
        let leaving = Worktree::new(&removed, project.clone(), "old".to_owned());
        store.add_project(&project, None);
        store.replace_worktrees(vec![adding, leaving], &project, &Default::default());
        let counting = |insertions| WorktreeStatus {
            insertions,
            ..Default::default()
        };
        let shown =
            |worktree: &WorktreeId, cx: &App| status_of(worktree, cx).map(|it| it.insertions);
        let written = |cx: &App| -> Vec<bool> {
            let workspace = saved_workspace(cx).unwrap();
            let listing = ListingState::default();
            let mut order = watch_order(workspace, None, true, &listing, false, &|_| {
                ProjectOrders::default()
            });
            mark_written(&mut order, |it| is_being_written(&WorktreeId::new(it), cx));
            let rows = &order.projects[0].worktrees;
            [&added, &removed]
                .map(|it| {
                    rows.iter()
                        .find(|row| row.folder == it.as_path())
                        .unwrap()
                        .is_being_written
                })
                .to_vec()
        };
        let cx = gpui::TestAppContext::single();

        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            hear_status_for_test(removed.clone(), counting(3), cx);
            begin_stage_for_test(&removed, &project, "old", Stage::PreDeleteHook, cx);
            hear_status_for_test(removed.clone(), counting(900), cx);
            hear_status_for_test(added.clone(), counting(900), cx);
            assert_eq!((shown(&removed, cx), shown(&added, cx)), (Some(3), None));
            assert_eq!(written(cx), [true, true]);

            let refused = StageFailure::PreDeleteHook {
                did_finish: true,
                said: String::new(),
            };
            fail_stage_for_test(&removed, refused, cx);
            hear_status_for_test(removed.clone(), counting(4), cx);
            assert_eq!(shown(&removed, cx), Some(4));
            assert_eq!(written(cx), [true, false]);
        });
    }

    #[test]
    fn git_follows_the_filters_text_once_typing_pauses_and_a_chevron_at_once() {
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            cx.default_global::<GitState>();
        });
        let show = |listing: &ListingState| cx.update(|cx| set_sidebar_listing(listing, cx));
        let followed = || cx.update(|cx| cx.global::<GitState>().sidebar_listing.clone());
        let pass = |time| {
            cx.executor().advance_clock(time);
            cx.run_until_parked();
        };
        let moment = Duration::from_millis(10);
        let mut listing = ListingState::default();

        for text in ["f", "fe"] {
            listing.set_filter_text(text.to_owned());
            show(&listing);
            pass(FILTER_PAUSE - moment);
            assert_eq!(followed(), ListingState::default(), "{text}");
        }
        pass(moment);
        assert_eq!(followed(), listing);

        listing.toggle_while_filtering(&ProjectId::new("/repos/acme"));
        show(&listing);
        assert_eq!(followed(), listing);
    }

    #[test]
    fn a_default_branch_is_looked_for_until_a_scan_answers_with_one_or_none() {
        let project = ProjectId::new("/repos/acme");
        let main = default_branch_for_test("origin/main");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            assert_eq!(
                default_branch_search(&project, cx),
                DefaultBranchSearch::Looking
            );
            hear_default_branch_for_test(project.clone(), Some(main.clone()), cx);
            assert_eq!(
                default_branch_search(&project, cx),
                DefaultBranchSearch::Found(&main)
            );
            hear_default_branch_for_test(project.clone(), None, cx);
            assert_eq!(
                default_branch_search(&project, cx),
                DefaultBranchSearch::NoneFound
            );
            assert_eq!(default_branch_of(&project, cx), None);
        });
    }

    #[test]
    fn detection_is_kept_beside_the_default_branch_in_force() {
        let project = ProjectId::new("/repos/acme");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            cx.default_global::<GitState>();
            let event = GitStateEvent::Branches {
                project: project.to_path_buf(),
                default_branch: Some(default_branch_for_test("develop")),
                detected_default_branch: Some("main".to_owned()),
                last_commits: HashMap::new(),
                tips: HashMap::new(),
            };
            take_event(event, cx);

            assert_eq!(trunk_of(&project, cx), Some("develop"));
            assert_eq!(detected_default_branch_of(&project, cx), Some("main"));
        });
    }

    #[test]
    fn a_missing_projects_default_branch_is_not_looked_for() {
        let project = ProjectId::new("/repos/gone");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            projects::set_missing(&project, true, cx);
            assert_eq!(
                default_branch_search(&project, cx),
                DefaultBranchSearch::NoneFound
            );
        });
    }

    #[test]
    fn a_project_gone_since_its_scan_has_no_default_branch_found_or_detected() {
        let project = ProjectId::new("/repos/gone");
        let main = default_branch_for_test("origin/main");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            hear_default_branch_for_test(project.clone(), Some(main.clone()), cx);
            assert_eq!(detected_default_branch_of(&project, cx), Some("main"));

            projects::set_missing(&project, true, cx);

            assert_eq!(
                default_branch_search(&project, cx),
                DefaultBranchSearch::NoneFound
            );
            assert_eq!(detected_default_branch_of(&project, cx), None);
            assert_eq!(default_branch_of(&project, cx), Some(&main));
        });
    }
}
