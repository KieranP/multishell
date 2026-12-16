//! What git says of each worktree row, as the daemon of its project's host
//! watches and reports it: status, the default branch, last commits and merges. See
//! Docs/design/worktrees/watching-and-status-reads.md.

mod badge;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use gpui::{App, Global, Task};
use multishell_core::model::project::{HostName, Project, ProjectId};
use multishell_core::model::settings::{ServiceIntegration, WorktreeSettings};
use multishell_core::model::tabs::TabRef;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::{
    Client, DefaultBranch, FileMarks, GitStateEvent, GitWatchOrder, MergeEvidence, MergeState,
    MergeVerdict, StatusCounting, WatchedPanel, WatchedProject, WatchedWorktree, WorktreeStatus,
};

pub(crate) use badge::{
    GitBadge, GitBadgeForm, GitBadgePart, RowBadgeFit, is_certainly_merged, line_count_words,
    merge_badge_applies, merged_summary, removal_note, row_badge_fit, shows_merged_badge,
    status_summary,
};

use crate::agents;
use crate::detail_cover::ShownCover;
use crate::files;
use crate::files_panel::{PanelPage, saved_page};
use crate::hosts::Hosts;
use crate::projects::{self, MissingProjects};
use crate::services::{self, OpenedCiRuns};
use crate::shared_settings::{self, SharedSettings, project_in_force};
use crate::sidebar::ListingState;
use crate::workspace::worktree_in_view;
use crate::workspace_state::{WorkspaceState, saved_workspace};
use crate::worktrees::{self, WorktreeStages, is_being_written};

/// Time passing ends a dead add's hold, and changes no record a watch compares.
const RELIST_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct GitState {
    statuses: HashMap<PathBuf, WorktreeStatus>,
    /// `None` where a scan found none, absent until the first scan.
    default_branches: HashMap<ProjectId, Option<DefaultBranch>>,
    last_commits: HashMap<ProjectId, HashMap<String, i64>>,
    /// The commit each worktree's branch is at, by branch.
    tips: HashMap<ProjectId, HashMap<String, String>>,
    merges: HashMap<ProjectId, HashMap<String, MergeVerdict>>,
    is_frontmost: bool,
    /// The workspace window is on screen, another app's in front of it or not.
    is_window_visible: bool,
    /// A shot or a script driving the helper reads as a window in front.
    is_always_frontmost: bool,
    /// The last order each host's daemon was sent, `None` naming this machine.
    sent: HashMap<Option<HostName>, GitWatchOrder>,
    /// What the sidebar lists besides the store, which decides the rows in view.
    sidebar_listing: ListingState,
    /// Lists a project again each minute while git is making a worktree in it
    /// or cannot read it.
    relisting: Option<Task<()>>,
}

impl Global for GitState {}

/// Of each worktree git has read. Apart from `GitState`, whose every change
/// builds the board again: these move on each save of a changed file.
#[derive(Default)]
pub(crate) struct FileMarksRead(HashMap<PathBuf, FileMarks>);

impl Global for FileMarksRead {}

impl GitState {
    fn reads_as_frontmost(&self) -> bool {
        self.is_frontmost || self.is_always_frontmost
    }
}

/// Hears the local daemon's watch, and sends each host's daemon what to
/// watch each time the workspace or the window's place in front changes.
pub(crate) fn start(is_always_frontmost: bool, cx: &mut App) {
    let Some(client) = Hosts::client(None, cx) else {
        return;
    };
    cx.set_global(GitState {
        is_always_frontmost,
        ..GitState::default()
    });
    hear(&client, cx);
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
    if let Some(state) = cx.try_global::<GitState>()
        && state.sidebar_listing != *listing
    {
        cx.global_mut::<GitState>().sidebar_listing = listing.clone();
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
    hear(client, cx);
    send_order(cx);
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

/// Whether the daemon keeps `page` of the worktree read, as it does the panel's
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

fn hear(client: &Client, cx: &mut App) {
    let mut events = client.git_state_events();
    cx.spawn(async move |cx| {
        while let Some(event) = events.recv().await {
            cx.update(|cx| take_event(event, cx));
        }
    })
    .detach();
}

fn take_event(event: GitStateEvent, cx: &mut App) {
    if !cx.has_global::<GitState>() {
        return;
    }
    match event {
        // Read before the writing began or amid it; the order that follows its
        // end asks again.
        GitStateEvent::Status { worktree, .. } if is_being_written(&worktree, cx) => return,
        GitStateEvent::Status { worktree, status } => {
            if !keep_status(worktree, status, cx) {
                return;
            }
        }
        GitStateEvent::Branches {
            project,
            default_branch,
            last_commits,
            tips,
        } => {
            let state = cx.global_mut::<GitState>();
            state
                .default_branches
                .insert(project.clone(), default_branch);
            state.last_commits.insert(project.clone(), last_commits);
            state.tips.insert(project, tips);
        }
        GitStateEvent::Merges { project, verdicts } => {
            cx.global_mut::<GitState>().merges.insert(project, verdicts);
        }
        GitStateEvent::ProjectPresence {
            project,
            is_missing,
        } => {
            let came_back = projects::set_missing(&project, is_missing, cx);
            if came_back {
                worktrees::refresh_project(project, cx).detach();
            }
        }
        GitStateEvent::SharedSettings { project, reading } => {
            shared_settings::hear_reading(project, reading, cx);
        }
        GitStateEvent::Services { project, services } => services::hear(project, services, cx),
        GitStateEvent::PullRequestPage { worktree, reading } => {
            services::hear_page(worktree, reading, cx);
        }
        GitStateEvent::CiPage { worktree, reading } => {
            services::hear_ci_page(worktree, reading, cx);
        }
        GitStateEvent::WorktreesChanged { project } => {
            worktrees::refresh_project(project, cx).detach();
        }
        // File tabs redraw themselves; the rest of the window has nothing new.
        GitStateEvent::FilesChanged { worktree, paths } => {
            files::hear_files_changed(files::FilesChanged { worktree, paths }, cx);
            return;
        }
    }
    cx.refresh_windows();
}

/// Whether the status moved, its marks aside, so the window draws it again.
fn keep_status(worktree: PathBuf, mut status: WorktreeStatus, cx: &mut App) -> bool {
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
    forget_gone(cx);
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

/// Drops what git said of worktrees and projects no longer listed, so one
/// made again in the same folder shows nothing until it is read.
fn forget_gone(cx: &mut App) {
    let (Some(workspace), true) = (saved_workspace(cx), cx.has_global::<GitState>()) else {
        return;
    };
    let worktrees: HashSet<WorktreeId> = workspace
        .worktrees
        .iter()
        .map(|it| it.id().clone())
        .collect();
    let projects: HashSet<ProjectId> = workspace
        .projects
        .iter()
        .map(|it| it.id().clone())
        .collect();
    let is_any_gone = cx
        .try_global::<FileMarksRead>()
        .is_some_and(|read| read.0.keys().any(|it| !worktrees.contains(it)));
    if is_any_gone {
        let read = cx.global_mut::<FileMarksRead>();
        read.0.retain(|worktree, _| worktrees.contains(worktree));
    }
    let state = cx.global_mut::<GitState>();
    state
        .statuses
        .retain(|worktree, _| worktrees.contains(worktree));
    state
        .default_branches
        .retain(|project, _| projects.contains(project));
    state
        .last_commits
        .retain(|project, _| projects.contains(project));
    state.tips.retain(|project, _| projects.contains(project));
    state.merges.retain(|project, _| projects.contains(project));
    services::forget_projects_but(|project| projects.contains(project), cx);
    services::forget_pages_but(|worktree| worktrees.contains(worktree), cx);
    shared_settings::forget_projects_but(|project| projects.contains(project), cx);
}

fn send_order(cx: &mut App) {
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
                hold_back_written(&mut order, |folder| is_being_written(folder, cx));
                let opened_runs = services::opened_ci_runs(cx);
                order.panel =
                    watched_panel(workspace, &order, in_view, is_read_behind, opened_runs);
                (state.sent.get(&host) != Some(&order)).then_some((host, client, order))
            })
            .collect();
    for (host, client, order) in orders {
        client.watch_git(order.clone());
        cx.global_mut::<GitState>().sent.insert(host, order);
    }
}

/// A row being written is asked nothing new, and wanted again once it is not,
/// which has it read at once.
fn hold_back_written(order: &mut GitWatchOrder, is_being_written: impl Fn(&Path) -> bool) {
    for worktree in order.projects.iter_mut().flat_map(|it| &mut it.worktrees) {
        worktree.is_wanted &= !is_being_written(&worktree.folder);
    }
}

/// The panel's worktree, where it is one of the order's own.
fn watched_panel(
    workspace: &SavedWorkspace,
    order: &GitWatchOrder,
    in_view: Option<&WorktreeId>,
    is_read_behind: bool,
    opened_runs: Vec<String>,
) -> Option<WatchedPanel> {
    let mut watched = order.projects.iter().flat_map(|it| &it.worktrees);
    let worktree = in_view.filter(|id| watched.any(|it| it.folder == **id))?;
    Some(WatchedPanel {
        worktree: worktree.clone(),
        page: shown_page(workspace),
        opened_runs,
        is_read_behind,
    })
}

/// Whether the panel, open on `page`, or an All changes tab shows `worktree`'s files.
fn shows_files_of(
    workspace: &SavedWorkspace,
    worktree: &WorktreeId,
    page: Option<PanelPage>,
) -> bool {
    let is_all_changes = |tab: &TabRef| matches!(tab, TabRef::AllChanges(_));
    page.is_some_and(PanelPage::follows_files)
        || workspace.shown_tabs(worktree).iter().any(is_all_changes)
}

/// This machine, each host a project names, and each one sent an order before,
/// which an empty order then stops watching a removed project.
fn ordered_hosts<'a>(
    workspace: &SavedWorkspace,
    sent: impl Iterator<Item = &'a Option<HostName>>,
) -> Vec<Option<HostName>> {
    let mut hosts: Vec<Option<HostName>> = workspace
        .projects
        .iter()
        .filter_map(|project| project.host.clone())
        .map(Some)
        .chain(sent.cloned())
        .collect();
    hosts.push(None);
    hosts.sort();
    hosts.dedup();
    hosts
}

/// What the daemon is told of a project from its settings in force.
#[derive(Default)]
struct ProjectOrders {
    default_branch_override: Option<String>,
    /// Where the app makes its worktrees.
    worktree_folder: Option<PathBuf>,
}

impl ProjectOrders {
    fn of(in_force: &Project, defaults: &WorktreeSettings, home: Option<&Path>) -> ProjectOrders {
        let settings = in_force.settings.effective_worktree_settings(defaults);
        let folder = settings.worktree_container(&in_force.name(), in_force.folder(), home);
        ProjectOrders {
            default_branch_override: in_force.settings.default_branch.clone(),
            worktree_folder: Some(folder),
        }
    }

    fn makes_worktrees_around(&self, worktree: &Path) -> bool {
        self.worktree_folder
            .as_ref()
            .is_some_and(|folder| worktree != folder && worktree.starts_with(folder))
    }
}

/// Every project on `host` and its worktrees; a row is wanted where the
/// sidebar or the board shows it, it is selected, or a checkout there would move it.
fn watch_order(
    workspace: &SavedWorkspace,
    host: Option<&str>,
    is_frontmost: bool,
    listing: &ListingState,
    is_board_shown: bool,
    orders_of: &dyn Fn(&Project) -> ProjectOrders,
) -> GitWatchOrder {
    let selected = workspace.selected_worktree_id.as_ref();
    let shown: HashSet<&WorktreeId> = listing.shown_rows(workspace).into_iter().collect();
    let is_on_board =
        |worktree: &WorktreeId| is_board_shown && workspace.sessions_in(worktree).next().is_some();
    let projects = workspace
        .projects
        .iter()
        .filter(|project| project.host.as_deref() == host)
        .map(|project| {
            let orders = orders_of(project);
            let watched = |worktree: &Worktree| {
                let is_in_view = selected == Some(worktree.id()) || shown.contains(worktree.id());
                WatchedWorktree {
                    folder: worktree.id().clone(),
                    branch: worktree.branch.clone(),
                    is_primary: worktree.is_primary,
                    is_bare: worktree.is_bare,
                    is_wanted: worktree.is_primary || is_in_view || is_on_board(worktree.id()),
                    is_in_view,
                    is_in_worktree_folder: orders.makes_worktrees_around(worktree.folder()),
                }
            };
            WatchedProject {
                folder: project.id().clone(),
                // The user's own settings decide, never the repository's file.
                integrations: ServiceIntegration::ALL
                    .into_iter()
                    .filter(|it| project.settings.enables(*it))
                    .collect(),
                worktrees: workspace.worktrees_of(project.id()).map(watched).collect(),
                default_branch_override: orders.default_branch_override,
            }
        })
        .collect();
    GitWatchOrder {
        projects,
        counting: StatusCounting {
            indicator: workspace.git_status_indicator,
            algorithm: workspace.diff_algorithm,
        },
        is_frontmost,
        panel: None,
    }
}

/// Its last status, `None` until git has answered.
pub(crate) fn status_of<'a>(worktree: &Path, cx: &'a App) -> Option<&'a WorktreeStatus> {
    cx.try_global::<GitState>()?.statuses.get(worktree)
}

/// What moves as its files do, `None` until git has answered.
pub(crate) fn file_marks_of(worktree: &Path, cx: &App) -> Option<FileMarks> {
    cx.try_global::<FileMarksRead>()?.0.get(worktree).copied()
}

/// The project's default branch as git's scan resolved it, the setting
/// included; `None` until the first scan, when main and master stand in.
pub(crate) fn trunk_of<'a>(project: &Path, cx: &'a App) -> Option<&'a str> {
    Some(&default_branch_of(project, cx)?.name_without_remote)
}

/// The base the project's merges are measured against; `None` until a scan finds one.
pub(crate) fn default_branch_of<'a>(project: &Path, cx: &'a App) -> Option<&'a DefaultBranch> {
    match default_branch_search(project, cx) {
        DefaultBranchSearch::Found(branch) => Some(branch),
        DefaultBranchSearch::Looking | DefaultBranchSearch::NoneFound => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefaultBranchSearch<'a> {
    Looking,
    NoneFound,
    Found(&'a DefaultBranch),
}

/// A project whose folder is gone is never scanned, so it is not being looked for.
pub(crate) fn default_branch_search<'a>(project: &Path, cx: &'a App) -> DefaultBranchSearch<'a> {
    let scanned = cx
        .try_global::<GitState>()
        .and_then(|state| state.default_branches.get(project));
    match scanned {
        Some(Some(branch)) => DefaultBranchSearch::Found(branch),
        Some(None) => DefaultBranchSearch::NoneFound,
        None if projects::is_missing(&project.to_path_buf(), cx) => DefaultBranchSearch::NoneFound,
        None => DefaultBranchSearch::Looking,
    }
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
    if !merge_badge_applies(worktree, trunk_of(&worktree.project_id, cx)) {
        return None;
    }
    cx.try_global::<GitState>()?
        .merges
        .get(&worktree.project_id)?
        .get(worktree.branch.as_ref()?)
}

/// Where its branch is now, which its listed `HEAD` says only at the next listing.
pub(crate) fn branch_tip_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a str> {
    let state = cx.try_global::<GitState>()?;
    let tips = state.tips.get(&worktree.project_id)?;
    Some(tips.get(worktree.branch.as_ref()?)?)
}

/// Seconds since the epoch of its branch's last commit.
pub(crate) fn last_commit_of(worktree: &Worktree, cx: &App) -> Option<i64> {
    let state = cx.try_global::<GitState>()?;
    let commits = state.last_commits.get(&worktree.project_id)?;
    commits.get(worktree.branch.as_ref()?).copied()
}

/// When its branch was last committed to, for the last-commit sort orders.
pub(crate) fn last_commit_time_of(worktree: &Worktree, cx: &App) -> Option<SystemTime> {
    let seconds = u64::try_from(last_commit_of(worktree, cx)?).ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
}

/// Reads its status now, past the pace, as `worktrees show` does; `false`
/// where git did not answer or the tree is being written.
pub(crate) async fn read_status_now(
    worktree: PathBuf,
    client: Client,
    cx: &mut gpui::AsyncApp,
) -> bool {
    if cx.update(|cx| is_being_written(&worktree, cx)) {
        return false;
    }
    let Ok(Some(status)) = client.read_status(worktree.clone()).await else {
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

#[cfg(test)]
pub(crate) fn set_frontmost_for_test(is_frontmost: bool, cx: &mut App) {
    cx.default_global::<GitState>().is_frontmost = is_frontmost;
}

#[cfg(test)]
pub(crate) fn order_for_test(cx: &App) -> &GitWatchOrder {
    &cx.global::<GitState>().sent[&None]
}

#[cfg(test)]
pub(crate) fn hear_status_for_test(worktree: PathBuf, status: WorktreeStatus, cx: &mut App) {
    if !cx.has_global::<GitState>() {
        cx.set_global(GitState::default());
    }
    take_event(GitStateEvent::Status { worktree, status }, cx);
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
        project: worktree.project_id.clone(),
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
    project: PathBuf,
    default_branch: Option<DefaultBranch>,
    cx: &mut App,
) {
    hear_branches_for_test(project, default_branch, &[], cx);
}

#[cfg(test)]
pub(crate) fn hear_branches_for_test(
    project: PathBuf,
    default_branch: Option<DefaultBranch>,
    tips: &[(&str, &str)],
    cx: &mut App,
) {
    cx.default_global::<GitState>();
    let event = GitStateEvent::Branches {
        project,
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
    use multishell_core::model::session::TerminalSession;

    use super::*;

    fn worktree(folder: &str, project: &Project, is_primary: bool) -> Worktree {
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
        let project = Path::new("/code/widgets");
        let main = Worktree::new(project, project.to_path_buf(), "main".to_owned());
        let feature = Worktree::new(
            Path::new("/code/widgets-feat"),
            project.to_path_buf(),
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
            follow_workspace(cx);
            crate::workspace_state::change(cx, |store| {
                store.replace_worktrees(vec![main.clone(), feature.clone()], project, &none)
            });
            follow_workspace(cx);
        });

        let status = cx.update(|cx| status_of(feature.id(), cx).cloned());
        assert_eq!(status, None);
    }

    #[test]
    fn a_merged_pull_request_is_proof_where_git_has_none_and_gits_own_proof_stands() {
        use multishell_daemon::{BranchServices, PullRequestState};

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
            shared_settings::hear_reading(project, reading, cx);
        });

        assert_eq!(ordered().as_deref(), Some("develop"));
    }

    #[test]
    fn the_panels_daemon_is_told_of_each_earlier_run_as_it_is_opened_and_closed() {
        use multishell_core::store::{StateFile, WorkspaceStore};

        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let project = folder.path().join("widgets");
        store.add_project(&project, None);
        let worktree = Worktree::new(&project, project.clone(), "abc".to_owned());
        store.replace_worktrees(vec![worktree], &project, &Default::default());
        store.select_worktree(Some(&project));
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            Hosts::start_for_test(cx);
            start(false, cx);
        });
        let told_after = |change: &dyn Fn(&mut App)| {
            cx.update(|cx| change(cx));
            cx.update(|cx| {
                let panel = cx.global::<GitState>().sent[&None].panel.clone();
                panel.unwrap().opened_runs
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
    fn the_panels_daemon_is_told_which_services_page_shows_and_of_none_while_it_is_shut() {
        use multishell_core::shared::files_panel::{FilesPanelMode, ServicePage};
        let folder = PathBuf::from("/code/widgets");
        let order = GitWatchOrder {
            projects: vec![WatchedProject {
                worktrees: vec![WatchedWorktree {
                    folder: folder.clone(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let page = |shows_files_panel, files_panel_mode| {
            let workspace = SavedWorkspace {
                shows_files_panel,
                files_panel_mode,
                ..SavedWorkspace::default()
            };
            watched_panel(&workspace, &order, Some(&folder), true, Vec::new())
                .unwrap()
                .page
        };

        assert_eq!(
            page(true, FilesPanelMode::CiRuns),
            Some(ServicePage::CiRuns)
        );
        assert_eq!(
            page(true, FilesPanelMode::PullRequest),
            Some(ServicePage::PullRequest)
        );
        assert_eq!(page(true, FilesPanelMode::Files), None);
        assert_eq!(page(false, FilesPanelMode::CiRuns), None);
    }

    #[test]
    fn a_status_whose_counts_stand_redraws_nothing_but_tells_the_panel_its_files_moved() {
        let worktree = PathBuf::from("/code/widgets");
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
    fn a_worktrees_files_are_shown_by_a_page_that_follows_them_or_an_all_changes_tab_in_front() {
        use multishell_core::store::{StateFile, WorkspaceStore};
        let kept = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(kept.path().join("state.json")));
        let folder = PathBuf::from("/code/widgets");
        store.add_project(&folder, None);
        let worktree = Worktree::new(&folder, folder.clone(), "abc".to_owned());
        store.replace_worktrees(vec![worktree], &folder, &Default::default());

        for (page, shows_files) in [
            (Some(PanelPage::Files), true),
            (Some(PanelPage::Changes), true),
            (Some(PanelPage::Search), true),
            (Some(PanelPage::Review), false),
            (Some(PanelPage::PullRequest), false),
            (Some(PanelPage::CiRuns), false),
            (None, false),
        ] {
            let workspace = store.workspace();
            assert_eq!(
                shows_files_of(workspace, &folder, page),
                shows_files,
                "{page:?}"
            );
        }
        store.open_all_changes_tab(&folder).unwrap();
        assert!(shows_files_of(store.workspace(), &folder, None));
        store.open_file_tab("a.txt", &folder).unwrap();
        assert!(!shows_files_of(store.workspace(), &folder, None));
    }

    #[test]
    fn a_collapsed_projects_rows_are_wanted_only_where_primary_or_selected() {
        let mut collapsed = Project::new(Path::new("/code/widgets"));
        collapsed.is_expanded = false;
        let open = Project::new(Path::new("/code/site"));
        let workspace = SavedWorkspace {
            worktrees: vec![
                worktree("/code/widgets", &collapsed, true),
                worktree("/code/widgets-feat", &collapsed, false),
                worktree("/code/widgets-fix", &collapsed, false),
                worktree("/code/site-docs", &open, false),
            ],
            selected_worktree_id: Some(PathBuf::from("/code/widgets-fix")),
            projects: vec![collapsed, open],
            ..SavedWorkspace::default()
        };

        let order = watch_order(
            &workspace,
            None,
            true,
            &ListingState::default(),
            false,
            &|_| ProjectOrders::default(),
        );

        let wanted: Vec<(&Path, bool)> = order
            .projects
            .iter()
            .flat_map(|project| &project.worktrees)
            .map(|it| (it.folder.as_path(), it.is_wanted))
            .collect();
        assert_eq!(
            wanted,
            [
                (Path::new("/code/widgets"), true),
                (Path::new("/code/widgets-feat"), false),
                (Path::new("/code/widgets-fix"), true),
                (Path::new("/code/site-docs"), true),
            ]
        );
        assert!(order.is_frontmost);
    }

    #[test]
    fn rows_the_filter_the_hidden_section_or_the_board_shows_are_wanted_in_a_collapsed_project() {
        let mut collapsed = Project::new(Path::new("/code/widgets"));
        collapsed.is_expanded = false;
        let mut workspace = SavedWorkspace {
            worktrees: vec![
                worktree("/code/widgets", &collapsed, true),
                worktree("/code/widgets-feat", &collapsed, false),
                worktree("/code/widgets-old", &collapsed, false),
                worktree("/code/widgets-live", &collapsed, false),
            ],
            hidden_worktree_ids: [PathBuf::from("/code/widgets-old")].into(),
            projects: vec![collapsed],
            ..SavedWorkspace::default()
        };
        let live = PathBuf::from("/code/widgets-live");
        workspace.sessions.push(TerminalSession::new(
            live.clone(),
            live.clone(),
            String::new(),
        ));
        let wanted = |listing: &ListingState, is_board_shown| -> Vec<bool> {
            watch_order(&workspace, None, true, listing, is_board_shown, &|_| {
                ProjectOrders::default()
            })
            .projects[0]
                .worktrees
                .iter()
                .map(|it| it.is_wanted)
                .collect()
        };
        let mut filtered = ListingState::default();
        filtered.set_filter_text("feat".to_owned());
        let mut showing_hidden = ListingState::default();
        showing_hidden.set_filter_text("widgets".to_owned());
        showing_hidden.toggle_hidden_section(&PathBuf::from("/code/widgets"));

        assert_eq!(wanted(&filtered, false), [true, true, false, false]);
        assert_eq!(wanted(&showing_hidden, false), [true, true, true, true]);
        assert_eq!(
            wanted(&ListingState::default(), true),
            [true, false, false, true]
        );
    }

    #[test]
    fn services_are_read_for_the_rows_drawn_and_only_through_the_integrations_turned_on() {
        let mut collapsed = Project::new(Path::new("/code/widgets"));
        collapsed.is_expanded = false;
        collapsed
            .settings
            .set_integration(ServiceIntegration::CircleCi, false);
        let workspace = SavedWorkspace {
            worktrees: vec![
                worktree("/code/widgets", &collapsed, true),
                worktree("/code/widgets.worktrees/feat", &collapsed, false),
                worktree("/code/widgets-fix", &collapsed, false),
            ],
            selected_worktree_id: Some(PathBuf::from("/code/widgets-fix")),
            projects: vec![collapsed],
            ..SavedWorkspace::default()
        };
        let defaults = WorktreeSettings {
            worktree_directory: "../{project}.worktrees".to_owned(),
            ..WorktreeSettings::default()
        };

        let order = watch_order(
            &workspace,
            None,
            true,
            &ListingState::default(),
            true,
            &|project| ProjectOrders::of(project, &defaults, None),
        );

        let project = &order.projects[0];
        assert_eq!(project.integrations, [ServiceIntegration::GitHub]);
        let rows: Vec<(bool, bool)> = project
            .worktrees
            .iter()
            .map(|it| (it.is_in_view, it.is_in_worktree_folder))
            .collect();
        assert_eq!(rows, [(false, false), (false, true), (true, false)]);
    }

    #[test]
    fn a_hidden_row_is_not_wanted_though_its_project_is_open() {
        let open = Project::new(Path::new("/code/site"));
        let workspace = SavedWorkspace {
            worktrees: vec![worktree("/code/site-old", &open, false)],
            hidden_worktree_ids: [PathBuf::from("/code/site-old")].into(),
            projects: vec![open],
            ..SavedWorkspace::default()
        };

        let order = watch_order(
            &workspace,
            None,
            true,
            &ListingState::default(),
            false,
            &|_| ProjectOrders::default(),
        );

        assert!(!order.projects[0].worktrees[0].is_wanted);
    }

    #[test]
    fn a_row_takes_no_status_while_its_tree_is_written_and_is_asked_of_again_after() {
        use crate::worktrees::{Stage, StageFailure, begin_stage_for_test, fail_stage_for_test};
        use multishell_core::store::{StateFile, WorkspaceStore};
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let project = PathBuf::from("/code/widgets");
        let removed = PathBuf::from("/code/widgets-old");
        let added = PathBuf::from("/code/widgets-new");
        let mut adding = Worktree::new(&added, project.clone(), "new".to_owned());
        adding.is_initializing = true;
        let leaving = Worktree::new(&removed, project.clone(), "old".to_owned());
        store.add_project(&project, None);
        store.replace_worktrees(vec![adding, leaving], &project, &Default::default());
        let counting = |insertions| WorktreeStatus {
            insertions,
            ..Default::default()
        };
        let shown = |worktree: &Path, cx: &App| status_of(worktree, cx).map(|it| it.insertions);
        let wanted = |cx: &App| -> Vec<bool> {
            let workspace = saved_workspace(cx).unwrap();
            let listing = ListingState::default();
            let mut order = watch_order(workspace, None, true, &listing, false, &|_| {
                ProjectOrders::default()
            });
            hold_back_written(&mut order, |it| is_being_written(it, cx));
            let rows = &order.projects[0].worktrees;
            [&added, &removed]
                .map(|it| rows.iter().find(|row| row.folder == *it).unwrap().is_wanted)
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
            assert_eq!(wanted(cx), [false, false]);

            let refused = StageFailure::NotRemoved(crate::alert_words::no_agent_chosen());
            fail_stage_for_test(&removed, refused, cx);
            hear_status_for_test(removed.clone(), counting(4), cx);
            assert_eq!(shown(&removed, cx), Some(4));
            assert_eq!(wanted(cx), [false, true]);
        });
    }

    #[test]
    fn each_hosts_order_holds_its_own_projects_and_no_others() {
        let mut remote = Project::new(Path::new("/srv/api"));
        remote.host = Some("build-box".to_owned());
        let workspace = SavedWorkspace {
            projects: vec![remote, Project::new(Path::new("/code/site"))],
            ..SavedWorkspace::default()
        };

        let folders = |host| -> Vec<PathBuf> {
            watch_order(
                &workspace,
                host,
                false,
                &ListingState::default(),
                false,
                &|_| ProjectOrders::default(),
            )
            .projects
            .into_iter()
            .map(|it| it.folder)
            .collect()
        };

        assert_eq!(folders(None), [Path::new("/code/site")]);
        assert_eq!(folders(Some("build-box")), [Path::new("/srv/api")]);
        assert!(folders(Some("elsewhere")).is_empty());
    }

    #[test]
    fn a_host_whose_last_project_went_is_still_sent_an_order() {
        let workspace = SavedWorkspace::default();
        let sent = [Some("build-box".to_owned())];

        let hosts = ordered_hosts(&workspace, sent.iter());

        assert_eq!(hosts, [None, Some("build-box".to_owned())]);
    }

    #[test]
    fn a_default_branch_is_looked_for_until_a_scan_answers_with_one_or_none() {
        let project = PathBuf::from("/repos/acme");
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
    fn a_missing_projects_default_branch_is_not_looked_for() {
        let project = PathBuf::from("/repos/gone");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            projects::set_missing(&project, true, cx);
            assert_eq!(
                default_branch_search(&project, cx),
                DefaultBranchSearch::NoneFound
            );
        });
    }
}
