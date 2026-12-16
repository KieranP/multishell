//! Each connection's watch over its worktrees' git state, read when files change and paced by what
//! reads cost. See Docs/design/worktrees/watching-and-status-reads.md.

mod change_routing;
mod folder_watcher;
mod ignore_verdicts;
mod merge_read_log;
mod order;
mod shared_settings;
mod status_read_log;
mod volume;
mod worktree_records;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::time::Instant;

use crate::debug_counts::DebugCounters;
use crate::git::{
    BranchScan, MergeState, MergeVerdict, PublishedBranches, UntrackedLineMemo, WorktreeStatus,
    branch_refs, git_executable, merge_read_slots, read_merges, read_status, scan_refs,
};
use crate::protocol::{Event, Frame};
use crate::services::{ScannedBranches, ServiceStandIn, ServiceWatchHandle, ServiceWatchSetup};
use change_routing::ChangeTargets;
use folder_watcher::reported_paths;
pub use folder_watcher::{FolderWatcher, WatcherBatch};
use ignore_verdicts::SharedIgnoreVerdicts;
use merge_read_log::{MERGE_READ_BUDGET, MergeReadKey, MergeReadLog};
pub use order::{GitStateEvent, GitWatchOrder, WatchedPanel, WatchedProject, WatchedWorktree};
pub use shared_settings::SharedSettingsReading;
use shared_settings::{MovedSharedSettings, SharedSettingsStamp, read_if_moved};
use status_read_log::{ReadTicket, StatusReadLog, StatusReadPace};
use worktree_records::{WorktreeRecords, common_git_directory};

/// A burst of changes settles this long before git is asked.
const SETTLE: Duration = Duration::from_millis(250);
/// Presence is checked each tick, and a shared volume's worktrees read.
const TICK: Duration = Duration::from_secs(5);
/// Every twelfth tick, a minute, reads every wanted row: the backstop for
/// what no event reports.
const TICKS_PER_ROUND: u64 = 12;
/// Status reads at once across the watch, as Swift's `maximumConcurrentReads`.
const STATUS_READ_WIDTH: usize = 8;
/// Branch scans at once: one project after another was the round's longest
/// wait at ten projects, and every one at once a burst of git.
const SCAN_WIDTH: usize = 4;
/// Taken as the trunk's name where none was found.
const USUAL_DEFAULT_BRANCH: &str = "main";

/// The connection's side of its watch; dropped, the watch ends.
pub(crate) struct GitWatchHandle(mpsc::UnboundedSender<Command>);

enum Command {
    Order(GitWatchOrder),
    ReadStatus {
        worktree: PathBuf,
        reply: oneshot::Sender<Option<WorktreeStatus>>,
    },
    ReadBranches {
        project: PathBuf,
        reply: oneshot::Sender<()>,
    },
    Fetched(PathBuf),
    LookForGitAgain,
    StandInServices {
        stand_in: Option<Arc<ServiceStandIn>>,
        reply: oneshot::Sender<()>,
    },
}

impl GitWatchHandle {
    pub(crate) fn start(
        frames: mpsc::Sender<Frame>,
        services: ServiceWatchSetup,
        counters: Arc<DebugCounters>,
    ) -> GitWatchHandle {
        let (commands, received) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut watch = GitWatch::new(frames, None, Some(services), counters);
            watch.adopt_git(git_executable().await);
            watch.run(received).await;
        });
        GitWatchHandle(commands)
    }

    pub(crate) fn order(&self, order: GitWatchOrder) {
        let _watch_ended = self.0.send(Command::Order(order));
    }

    /// Read now, past the pace and beside any read under way; `None` for a
    /// worktree not watched or a read that failed.
    pub(crate) fn read_status(
        &self,
        worktree: PathBuf,
    ) -> oneshot::Receiver<Option<WorktreeStatus>> {
        let (reply, answer) = oneshot::channel();
        let _watch_ended = self.0.send(Command::ReadStatus { worktree, reply });
        answer
    }

    /// A scan begun after this call and the merges it moves, answered once
    /// their events are sent; dropped for a project not watched.
    pub(crate) fn read_branches(&self, project: PathBuf) -> oneshot::Receiver<()> {
        let (reply, answer) = oneshot::channel();
        let _watch_ended = self.0.send(Command::ReadBranches { project, reply });
        answer
    }

    /// After the orders before it; dropped where this host has no git.
    pub(crate) fn stand_in_services(
        &self,
        stand_in: Option<Arc<ServiceStandIn>>,
    ) -> oneshot::Receiver<()> {
        let (reply, answer) = oneshot::channel();
        let _watch_ended = self.0.send(Command::StandInServices { stand_in, reply });
        answer
    }

    /// What to call once a fetch of `project` has landed.
    pub(crate) fn fetch_noter(&self, project: PathBuf) -> impl FnOnce() + Send + 'static {
        let commands = self.0.clone();
        move || {
            let _watch_ended = commands.send(Command::Fetched(project));
        }
    }

    /// What to call once the login shell has answered again, as git may be
    /// installed since, or somewhere else.
    pub(crate) fn login_shell_noter(&self) -> impl FnOnce() + Send + 'static {
        let commands = self.0.clone();
        move || {
            let _watch_ended = commands.send(Command::LookForGitAgain);
        }
    }
}

/// What a row's next read is for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Pending {
    #[default]
    Nothing,
    /// Changes within the worktree, read only where git does not ignore one.
    Paths(Vec<PathBuf>),
    Everything,
}

impl Pending {
    fn add(&mut self, more: Pending) {
        *self = match (std::mem::take(self), more) {
            (Pending::Everything, _) | (_, Pending::Everything) => Pending::Everything,
            (Pending::Paths(mut paths), Pending::Paths(more)) => {
                paths.extend(more);
                Pending::Paths(paths)
            }
            (Pending::Nothing, more) => more,
            (pending, Pending::Nothing) => pending,
        }
    }
}

struct Row {
    project: PathBuf,
    order: WatchedWorktree,
    real_folder: PathBuf,
    is_on_shared_volume: bool,
    due: Option<Instant>,
    pending: Pending,
    reported: Option<WorktreeStatus>,
    /// The branch a status last asked the app to list again for.
    reported_branch_mismatch: Option<Option<String>>,
    ignore: SharedIgnoreVerdicts,
}

impl Row {
    fn is_wanted(&self) -> bool {
        self.order.is_wanted && !self.order.is_bare
    }
}

/// What a merge verdict was reached on; it stands until one of these moves.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MergeBasis {
    base: String,
    base_tip: String,
    branch_tip: String,
    is_upstream_gone: bool,
}

#[derive(Default)]
struct ProjectWatch {
    order: WatchedProject,
    real_folder: Option<PathBuf>,
    common: Option<PathBuf>,
    is_missing: bool,
    /// Of its `.multishell.json` as last read; `None` before the first read.
    shared_settings_stamp: Option<SharedSettingsStamp>,
    records: WorktreeRecords,
    scan_due: Option<Instant>,
    is_scanning: bool,
    scans_again: bool,
    scan: Option<BranchScan>,
    reported_branches: Option<GitStateEvent>,
    merge_bases: HashMap<String, MergeBasis>,
    merges: HashMap<String, MergeVerdict>,
    is_reading_merges: bool,
    reads_merges_again: bool,
    /// Its next merge reads draw on the round's budget, not one of their own.
    merges_share_round: bool,
    branch_askers: BranchAskers,
}

/// Who waits on a project's branches and merges, by what they wait for next.
#[derive(Default)]
struct BranchAskers {
    next_scan: Vec<oneshot::Sender<()>>,
    this_scan: Vec<oneshot::Sender<()>>,
    merges: Vec<oneshot::Sender<()>>,
}

enum Finished {
    Status {
        worktree: PathBuf,
        ticket: ReadTicket,
        read: Option<(WorktreeStatus, Duration)>,
        reply: Option<oneshot::Sender<Option<WorktreeStatus>>>,
    },
    Scan {
        project: PathBuf,
        scan: Option<(BranchScan, PublishedBranches)>,
    },
    Merges {
        project: PathBuf,
        states: HashMap<String, (MergeState, MergeBasis)>,
        costs: HashMap<String, Duration>,
    },
    GitDirectory {
        project: PathBuf,
        real_folder: Option<PathBuf>,
        common: Option<PathBuf>,
        records: WorktreeRecords,
    },
}

struct GitWatch {
    git: Option<PathBuf>,
    /// `None` without git, which is how their tools find a repository.
    services: Option<ServiceWatchHandle>,
    /// Taken as git is first found, which starts them.
    services_setup: Option<ServiceWatchSetup>,
    frames: mpsc::Sender<Frame>,
    outbox: Vec<GitStateEvent>,
    /// Answered once the outbox is sent, so an asker has heard what moved.
    askers_to_answer: Vec<oneshot::Sender<()>>,
    order: GitWatchOrder,
    log: StatusReadLog,
    memo: UntrackedLineMemo,
    rows: HashMap<PathBuf, Row>,
    projects: HashMap<PathBuf, ProjectWatch>,
    watcher: Option<FolderWatcher>,
    finished: mpsc::UnboundedSender<Finished>,
    finished_reads: Option<mpsc::UnboundedReceiver<Finished>>,
    merge_read_slots: Arc<Semaphore>,
    status_read_slots: Arc<Semaphore>,
    scan_slots: Arc<Semaphore>,
    merge_log: MergeReadLog,
    ticks: u64,
    counters: Arc<DebugCounters>,
}

impl GitWatch {
    fn new(
        frames: mpsc::Sender<Frame>,
        git: Option<PathBuf>,
        services_setup: Option<ServiceWatchSetup>,
        counters: Arc<DebugCounters>,
    ) -> GitWatch {
        let (finished, finished_reads) = mpsc::unbounded_channel();
        GitWatch {
            git,
            services: None,
            services_setup,
            frames,
            outbox: Vec::new(),
            askers_to_answer: Vec::new(),
            order: GitWatchOrder::default(),
            log: StatusReadLog::new(StatusReadPace::STANDARD),
            memo: UntrackedLineMemo::default(),
            rows: HashMap::new(),
            projects: HashMap::new(),
            watcher: None,
            finished,
            finished_reads: Some(finished_reads),
            merge_read_slots: merge_read_slots(),
            status_read_slots: Arc::new(Semaphore::new(STATUS_READ_WIDTH)),
            scan_slots: Arc::new(Semaphore::new(SCAN_WIDTH)),
            merge_log: MergeReadLog::new(MERGE_READ_BUDGET),
            ticks: 0,
            counters,
        }
    }

    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Command>) {
        let (batch_sender, mut batches) = mpsc::unbounded_channel();
        self.watcher = FolderWatcher::start(batch_sender).ok();
        let Some(mut finished) = self.finished_reads.take() else {
            return;
        };
        let mut ticks = tokio::time::interval_at(Instant::now() + TICK, TICK);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let wake = self.next_wake();
            tokio::select! {
                command = commands.recv() => match command {
                    None => break,
                    Some(Command::Order(order)) => self.apply_order(order).await,
                    Some(Command::ReadStatus { worktree, reply }) => self.force_read(&worktree, reply),
                    Some(Command::ReadBranches { project, reply }) => self.force_scan(&project, reply),
                    Some(Command::Fetched(project)) => {
                        if let Some(services) = &self.services {
                            services.fetched(project);
                        }
                    }
                    Some(Command::LookForGitAgain) => self.adopt_git(git_executable().await),
                    Some(Command::StandInServices { stand_in, reply }) => {
                        if let Some(services) = &self.services {
                            services.stand_in(stand_in, reply);
                        }
                    }
                },
                Some(batch) = batches.recv() => self.take_batch(batch).await,
                Some(done) = finished.recv() => self.finish(done).await,
                _ = ticks.tick() => self.tick().await,
                () = sleep_until(wake), if wake.is_some() => self.start_due_work(),
            }
            for event in std::mem::take(&mut self.outbox) {
                if self
                    .frames
                    .send(Frame::Event(Event::GitState(event)))
                    .await
                    .is_err()
                {
                    return;
                }
            }
            for asker in self.askers_to_answer.drain(..) {
                let _asker_gone = asker.send(());
            }
        }
    }

    /// Where there was none, each project is listed and read as one back from
    /// missing. One no longer found leaves the one in use.
    fn adopt_git(&mut self, found: Option<PathBuf>) {
        let Some(git) = found.filter(|found| self.git.as_ref() != Some(found)) else {
            return;
        };
        let had_git = self.git.replace(git.clone()).is_some();
        if let Some(services) = &self.services {
            services.adopt_git(git);
        } else if let Some(setup) = self.services_setup.take() {
            let services = ServiceWatchHandle::start(git, self.frames.clone(), setup);
            services.order(self.order.clone());
            self.services = Some(services);
        }
        if !had_git {
            for project in self.projects.keys() {
                self.find_git_directory(project.clone(), false);
            }
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        let rows = self.rows.values().filter_map(|row| row.due);
        let scans = self
            .projects
            .values()
            .filter_map(|project| project.scan_due);
        rows.chain(scans).min()
    }

    async fn apply_order(&mut self, order: GitWatchOrder) {
        let counting_changed = order.counting != self.order.counting;
        let came_to_front = order.is_frontmost && !self.order.is_frontmost;
        if let Some(services) = &self.services {
            services.order(order.clone());
        }
        let mut new_projects = Vec::new();
        let mut rescanned = HashSet::new();
        let mut newly_wanted = Vec::new();
        let kept: HashSet<&Path> = order
            .projects
            .iter()
            .map(|it| it.folder.as_path())
            .collect();
        self.projects
            .retain(|folder, _| kept.contains(folder.as_path()));
        let worktrees: HashSet<&Path> = order
            .projects
            .iter()
            .flat_map(|project| project.worktrees.iter().map(|it| it.folder.as_path()))
            .collect();
        let gone: Vec<PathBuf> = self
            .rows
            .keys()
            .filter(|folder| !worktrees.contains(folder.as_path()))
            .cloned()
            .collect();
        for folder in gone {
            self.rows.remove(&folder);
            self.log.forget(&folder);
            self.memo.forget(&folder);
        }
        let unresolved: Vec<PathBuf> = order
            .projects
            .iter()
            .flat_map(|project| &project.worktrees)
            .map(|worktree| worktree.folder.clone())
            .filter(|folder| !self.rows.contains_key(folder))
            .collect();
        let resolved = resolve_folders(unresolved).await;
        for project in &order.projects {
            if !self.projects.contains_key(&project.folder) {
                let watch = self.watch_project(project).await;
                self.outbox.push(GitStateEvent::ProjectPresence {
                    project: project.folder.clone(),
                    is_missing: watch.is_missing,
                });
                self.projects.insert(project.folder.clone(), watch);
                new_projects.push(project.folder.clone());
            }
            let Some(watch) = self.projects.get_mut(&project.folder) else {
                continue;
            };
            let is_moved = match order.is_frontmost {
                true => watch.order != *project,
                false => watch.order.default_branch_override != project.default_branch_override,
            };
            if is_moved {
                rescanned.insert(project.folder.clone());
            }
            watch.order = project.clone();
            for worktree in &project.worktrees {
                let is_newly_wanted = match self.rows.get_mut(&worktree.folder) {
                    Some(row) => {
                        let was_wanted = row.order.is_wanted;
                        if row.order.branch != worktree.branch {
                            row.reported_branch_mismatch = None;
                        }
                        row.order = worktree.clone();
                        let is_newly_wanted = worktree.is_wanted && !was_wanted;
                        if is_newly_wanted {
                            // The app drops what it hears of a tree being written.
                            row.reported = None;
                        }
                        is_newly_wanted
                    }
                    None => {
                        let (real_folder, is_on_shared_volume) = resolved
                            .get(&worktree.folder)
                            .cloned()
                            .unwrap_or_else(|| (worktree.folder.clone(), false));
                        self.rows.insert(
                            worktree.folder.clone(),
                            Row {
                                project: project.folder.clone(),
                                order: worktree.clone(),
                                real_folder,
                                is_on_shared_volume,
                                due: None,
                                pending: Pending::Nothing,
                                reported: None,
                                reported_branch_mismatch: None,
                                ignore: SharedIgnoreVerdicts::default(),
                            },
                        );
                        worktree.is_wanted
                    }
                };
                if is_newly_wanted {
                    newly_wanted.push(worktree.folder.clone());
                }
            }
        }
        if !new_projects.is_empty() {
            self.read_moved_shared_settings().await;
        }
        if counting_changed {
            self.log.invalidate();
        }
        if came_to_front {
            // The global excludes file may have changed while behind, raising no event.
            self.forget_ignore_answers();
        }
        let was_read_behind = self.order.worktree_read_behind().map(Path::to_path_buf);
        self.order = order;
        self.arm_watcher().await;
        if counting_changed || came_to_front {
            self.read_everything();
            if came_to_front {
                self.check_every_projects_records().await;
            }
            return;
        }
        let read_behind = self.order.worktree_read_behind().map(Path::to_path_buf);
        if !self.order.is_frontmost
            && read_behind != was_read_behind
            && let Some(folder) = read_behind
            && self.rows.get(&folder).is_some_and(Row::is_wanted)
        {
            newly_wanted.push(folder);
        }
        // A new or newly shown row's files were written before the watcher
        // saw them, so no event brings them.
        for folder in newly_wanted {
            self.ask_for_read(&folder, Pending::Everything, false);
        }
        for project in rescanned.into_iter().chain(new_projects) {
            self.ask_for_scan(&project, false);
        }
    }

    async fn watch_project(&self, project: &WatchedProject) -> ProjectWatch {
        let folder = project.folder.clone();
        let (real_folder, is_missing) =
            off_the_runtime(move || (std::fs::canonicalize(&folder).ok(), !folder.is_dir()))
                .await
                .unwrap_or((None, true));
        let common = match (&self.git, &real_folder) {
            (Some(git), Some(folder)) => common_git_directory(git, folder).await,
            _ => None,
        };
        ProjectWatch {
            is_missing,
            records: read_records(common.clone()).await,
            real_folder,
            common,
            ..ProjectWatch::default()
        }
    }

    fn forget_ignore_answers(&self) {
        for row in self.rows.values() {
            row.ignore.with(|verdicts| verdicts.forget_all());
        }
    }

    /// Every worktree folder and git directory, and each project's parent,
    /// whose events say the project went or came back.
    async fn arm_watcher(&self) {
        let Some(watcher) = &self.watcher else {
            return;
        };
        let mut recursive: Vec<PathBuf> = self
            .rows
            .values()
            .map(|row| row.real_folder.clone())
            .collect();
        recursive.extend(
            self.projects
                .values()
                .filter_map(|project| project.common.clone()),
        );
        // A missing project has no real folder; its parent as named still
        // reports it coming back.
        let parents: Vec<PathBuf> = self
            .projects
            .iter()
            .filter_map(|(folder, project)| {
                let folder = project.real_folder.as_ref().unwrap_or(folder);
                Some(folder.parent()?.to_path_buf())
            })
            .collect();
        watcher.watch_only(&recursive, &parents).await;
    }

    fn read_everything(&mut self) {
        let wanted: Vec<PathBuf> = self.wanted_rows().collect();
        for folder in wanted {
            self.ask_for_read(&folder, Pending::Everything, false);
        }
        self.scan_every_project();
    }

    /// One round: the projects' merge re-asks share one budget.
    fn scan_every_project(&mut self) {
        self.merge_log.begin_round();
        // A scan only the front asks for; a flag left set would bill a later
        // lone scan to this round.
        if !self.order.is_frontmost {
            return;
        }
        let projects: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for project in projects {
            if let Some(watch) = self.projects.get_mut(&project) {
                watch.merges_share_round = true;
            }
            self.ask_for_scan(&project, false);
        }
    }

    fn wanted_rows(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.rows
            .iter()
            .filter(|(_, row)| row.is_wanted())
            .map(|(folder, _)| folder.clone())
    }

    /// Behind another app, only for the worktree whose files are on screen. A
    /// burst is never pushed back by the next change, nor a read sooner than the pace.
    fn ask_for_read(&mut self, folder: &Path, pending: Pending, settles: bool) {
        if !self.order.is_frontmost && self.order.worktree_read_behind() != Some(folder) {
            return;
        }
        let Some(row) = self.rows.get_mut(folder) else {
            return;
        };
        row.pending.add(pending);
        // Read again once the read under way lands: the change may postdate it.
        if self.log.is_reading(folder) {
            return;
        }
        let now = Instant::now();
        let earliest = if settles { now + SETTLE } else { now };
        let paced = self
            .log
            .next_due(folder)
            .map_or(earliest, |due| earliest.max(Instant::from_std(due)));
        row.due = Some(row.due.map_or(paced, |due| due.min(paced)));
    }

    fn ask_for_scan(&mut self, project: &Path, settles: bool) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        if watch.is_scanning {
            watch.scans_again = true;
            return;
        }
        let due = Instant::now() + if settles { SETTLE } else { Duration::ZERO };
        watch.scan_due = Some(watch.scan_due.map_or(due, |current| current.min(due)));
    }

    fn start_due_work(&mut self) {
        let now = Instant::now();
        let due_rows: Vec<PathBuf> = self
            .rows
            .iter()
            .filter(|(_, row)| row.due.is_some_and(|due| due <= now))
            .map(|(folder, _)| folder.clone())
            .collect();
        for folder in due_rows {
            let Some(row) = self.rows.get_mut(&folder) else {
                continue;
            };
            row.due = None;
            if self.log.is_reading(&folder) {
                continue;
            }
            // A read forced meanwhile moved the pace on, so this one waits again.
            if !self.log.is_due(&folder, now.into_std()) {
                row.due = self.log.next_due(&folder).map(Instant::from_std);
                continue;
            }
            let pending = std::mem::take(&mut row.pending);
            if pending != Pending::Nothing {
                self.start_read(&folder, pending, None);
            }
        }
        let due_scans: Vec<PathBuf> = self
            .projects
            .iter()
            .filter(|(_, project)| project.scan_due.is_some_and(|due| due <= now))
            .map(|(folder, _)| folder.clone())
            .collect();
        for project in due_scans {
            self.start_scan(&project);
        }
    }

    fn start_read(
        &mut self,
        folder: &Path,
        pending: Pending,
        reply: Option<oneshot::Sender<Option<WorktreeStatus>>>,
    ) {
        let (Some(git), Some(row)) = (self.git.clone(), self.rows.get(folder)) else {
            if let Some(reply) = reply {
                let _asker_gone = reply.send(None);
            }
            return;
        };
        let base = self
            .projects
            .get(&row.project)
            .and_then(|project| project.scan.as_ref()?.default_branch.clone());
        let (ignore, real_folder) = (row.ignore.clone(), row.real_folder.clone());
        let (counting, memo, finished) = (
            self.order.counting,
            self.memo.clone(),
            self.finished.clone(),
        );
        let ticket = self.log.begin(folder);
        let worktree = folder.to_path_buf();
        let slots = self.status_read_slots.clone();
        tokio::spawn(async move {
            // Timed from the slot, or a wait for one would pace the row out.
            let _slot = slots.acquire_owned().await;
            let is_ignored = match &pending {
                Pending::Paths(paths) => {
                    !ignore
                        .has_changes_git_does_not_ignore(&git, &real_folder, paths)
                        .await
                }
                Pending::Nothing | Pending::Everything => false,
            };
            let read = if is_ignored {
                None
            } else {
                let started = Instant::now();
                let status = read_status(&git, &worktree, counting, base.as_ref(), &memo).await;
                status.ok().map(|status| (status, started.elapsed()))
            };
            let _watch_ended = finished.send(Finished::Status {
                worktree,
                ticket,
                read,
                reply,
            });
        });
    }

    fn force_read(&mut self, worktree: &Path, reply: oneshot::Sender<Option<WorktreeStatus>>) {
        self.start_read(worktree, Pending::Everything, Some(reply));
    }

    /// A scan under way may have read the refs before what it is asked over.
    fn force_scan(&mut self, project: &Path, reply: oneshot::Sender<()>) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        watch.branch_askers.next_scan.push(reply);
        if !watch.is_scanning {
            self.start_scan(project);
        }
    }

    fn start_scan(&mut self, project: &Path) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        // Left due with no git to run, it would wake the watch at once forever.
        watch.scan_due = None;
        let askers = std::mem::take(&mut watch.branch_askers.next_scan);
        let Some(git) = self.git.clone() else {
            self.askers_to_answer.extend(askers);
            return;
        };
        watch.branch_askers.this_scan.extend(askers);
        watch.is_scanning = true;
        let override_name = watch.order.default_branch_override.clone();
        let checked_out: HashSet<String> = watch
            .order
            .worktrees
            .iter()
            .filter_map(|it| it.branch.clone())
            .collect();
        let (folder, finished) = (project.to_path_buf(), self.finished.clone());
        let slots = self.scan_slots.clone();
        tokio::spawn(async move {
            let _slot = slots.acquire_owned().await;
            let scan = async {
                let refs = branch_refs(&git, &folder).await?;
                let scan = scan_refs(&git, &folder, &refs, override_name.as_deref()).await?;
                Some((scan, PublishedBranches::of(&refs, &checked_out)))
            }
            .await;
            let _watch_ended = finished.send(Finished::Scan {
                project: folder,
                scan,
            });
        });
    }

    async fn finish(&mut self, finished: Finished) {
        match finished {
            Finished::Status {
                worktree,
                ticket,
                read,
                reply,
            } => self.finish_read(&worktree, &ticket, read, reply),
            Finished::Scan { project, scan } => self.finish_scan(&project, scan),
            Finished::Merges {
                project,
                states,
                costs,
            } => self.finish_merges(&project, states, costs),
            Finished::GitDirectory {
                project,
                real_folder,
                common,
                records,
            } => {
                self.finish_git_directory(&project, real_folder, common, records)
                    .await;
            }
        }
    }

    /// A project back from missing is watched and read as a new one, and
    /// listed again: a worktree added before its records were read is in them.
    async fn finish_git_directory(
        &mut self,
        project: &Path,
        real_folder: Option<PathBuf>,
        common: Option<PathBuf>,
        records: WorktreeRecords,
    ) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        self.outbox.push(GitStateEvent::WorktreesChanged {
            project: project.to_path_buf(),
        });
        watch.real_folder = real_folder;
        watch.records = records;
        watch.common = common;
        self.arm_watcher().await;
        let rows: Vec<PathBuf> = self
            .wanted_rows()
            .filter(|folder| self.rows[folder].project == project)
            .collect();
        for folder in rows {
            self.ask_for_read(&folder, Pending::Everything, false);
        }
        self.ask_for_scan(project, false);
    }

    fn finish_read(
        &mut self,
        worktree: &Path,
        ticket: &ReadTicket,
        read: Option<(WorktreeStatus, Duration)>,
        reply: Option<oneshot::Sender<Option<WorktreeStatus>>>,
    ) {
        let counts = self.log.finish(ticket, read.is_some());
        if let Some(reply) = reply {
            let _asker_gone = reply.send(read.as_ref().map(|(status, _)| status.clone()));
        }
        let Some(row) = self.rows.get_mut(worktree) else {
            return;
        };
        if let (true, Some((status, cost))) = (counts, read) {
            self.log.remember(worktree, cost, std::time::Instant::now());
            let is_new_branch = status.branch != row.order.branch
                && row.reported_branch_mismatch.as_ref() != Some(&status.branch);
            if is_new_branch {
                row.reported_branch_mismatch = Some(status.branch.clone());
                self.outbox.push(GitStateEvent::WorktreesChanged {
                    project: row.project.clone(),
                });
            }
            if row.reported.as_ref() != Some(&status) {
                row.reported = Some(status.clone());
                self.outbox.push(GitStateEvent::Status {
                    worktree: worktree.to_path_buf(),
                    status,
                });
            }
        }
        if row.pending != Pending::Nothing && row.due.is_none() {
            let pending = std::mem::take(&mut row.pending);
            self.ask_for_read(worktree, pending, true);
        }
    }

    fn finish_scan(&mut self, project: &Path, scan: Option<(BranchScan, PublishedBranches)>) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        watch.is_scanning = false;
        let scans_again = std::mem::take(&mut watch.scans_again);
        let (scan, published) = scan.unzip();
        if let Some(services) = &self.services {
            let trunk = scan
                .as_ref()
                .and_then(|it| it.default_branch.as_ref())
                .map_or(USUAL_DEFAULT_BRANCH, |it| &it.name_without_remote)
                .to_owned();
            let branches = published.map(|published| ScannedBranches { trunk, published });
            services.scanned(project.to_path_buf(), branches);
        }
        if let Some(scan) = scan {
            let base_moved =
                watch.scan.as_ref().map(|it| &it.default_branch) != Some(&scan.default_branch);
            let branches = GitStateEvent::Branches {
                project: project.to_path_buf(),
                default_branch: scan.default_branch.clone(),
                last_commits: scan.last_commits.clone(),
                tips: tips_of_worktrees(&watch.order, &scan),
            };
            if watch.reported_branches.as_ref() != Some(&branches) {
                self.outbox.push(branches.clone());
                watch.reported_branches = Some(branches);
            }
            watch.scan = Some(scan);
            if base_moved {
                // What a branch never pushed counts as ahead is measured from the base.
                let rows: Vec<PathBuf> = self
                    .wanted_rows()
                    .filter(|folder| self.rows[folder].project == project)
                    .collect();
                for folder in rows {
                    self.ask_for_read(&folder, Pending::Everything, false);
                }
            }
            self.read_merges(project);
        }
        if let Some(watch) = self.projects.get_mut(project) {
            let askers = std::mem::take(&mut watch.branch_askers.this_scan);
            watch.branch_askers.merges.extend(askers);
            if !watch.branch_askers.next_scan.is_empty() {
                self.start_scan(project);
            } else if scans_again {
                self.ask_for_scan(project, true);
            }
        }
        self.answer_once_merges_are_read(project);
    }

    fn answer_once_merges_are_read(&mut self, project: &Path) {
        if let Some(watch) = self.projects.get_mut(project)
            && !watch.is_reading_merges
        {
            self.askers_to_answer
                .append(&mut watch.branch_askers.merges);
        }
    }

    /// Reads the verdicts whose basis moved, and drops those of branches no
    /// longer badgeable: gone, the trunk, primary, bare and detached worktrees.
    fn read_merges(&mut self, project: &Path) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        if watch.is_reading_merges {
            watch.reads_merges_again = true;
            return;
        }
        let Some(scan) = watch.scan.clone() else {
            return;
        };
        let bases = merge_bases(&watch.order, &scan);
        let gone: Vec<String> = watch
            .merge_bases
            .keys()
            .chain(watch.merges.keys())
            .filter(|branch| !bases.contains_key(*branch))
            .cloned()
            .collect();
        for branch in &gone {
            self.merge_log.forget(&MergeReadKey::new(project, branch));
        }
        let before = watch.merges.len();
        watch.merges.retain(|branch, _| bases.contains_key(branch));
        watch
            .merge_bases
            .retain(|branch, _| bases.contains_key(branch));
        if watch.merges.len() != before {
            self.outbox.push(GitStateEvent::Merges {
                project: project.to_path_buf(),
                verdicts: watch.merges.clone(),
            });
        }
        let is_sharing_round = std::mem::take(&mut watch.merges_share_round);
        let moved: Vec<MergeReadKey> = bases
            .iter()
            .filter(|(branch, basis)| watch.merge_bases.get(*branch) != Some(*basis))
            .map(|(branch, _)| MergeReadKey::new(project, branch))
            .collect();
        let Some(git) = self.git.clone() else {
            return;
        };
        if moved.is_empty() {
            return;
        }
        // The rest keep their stale basis, so a later round asks them.
        let admitted = self.merge_log.admit(&moved, is_sharing_round);
        let unread: HashMap<String, MergeBasis> = admitted
            .iter()
            .filter_map(|key| {
                let branch = key.branch().to_owned();
                Some((branch.clone(), bases.get(&branch)?.clone()))
            })
            .collect();
        watch.is_reading_merges = true;
        let (folder, finished) = (project.to_path_buf(), self.finished.clone());
        let slots = self.merge_read_slots.clone();
        tokio::spawn(async move {
            let branches: Vec<String> = unread.keys().cloned().collect();
            let readings = read_merges(&git, &folder, &branches, &scan, &slots).await;
            let costs = readings
                .iter()
                .map(|(branch, reading)| (branch.clone(), reading.cost))
                .collect();
            let states = readings
                .into_iter()
                .filter_map(|(branch, reading)| {
                    let basis = unread.get(&branch)?.clone();
                    Some((branch, (reading.state?, basis)))
                })
                .collect();
            let _watch_ended = finished.send(Finished::Merges {
                project: folder,
                states,
                costs,
            });
        });
    }

    fn finish_merges(
        &mut self,
        project: &Path,
        states: HashMap<String, (MergeState, MergeBasis)>,
        costs: HashMap<String, Duration>,
    ) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        let now = std::time::Instant::now();
        for (branch, cost) in costs {
            self.merge_log
                .remember(MergeReadKey::new(project, &branch), cost, now);
        }
        watch.is_reading_merges = false;
        let mut is_changed = false;
        for (branch, (state, basis)) in states {
            let verdict = MergeVerdict {
                state,
                branch_tip: basis.branch_tip.clone(),
            };
            is_changed |= watch.merges.get(&branch) != Some(&verdict);
            watch.merges.insert(branch.clone(), verdict);
            watch.merge_bases.insert(branch, basis);
        }
        if is_changed {
            self.outbox.push(GitStateEvent::Merges {
                project: project.to_path_buf(),
                verdicts: watch.merges.clone(),
            });
        }
        if std::mem::take(&mut watch.reads_merges_again) {
            self.read_merges(project);
        }
        self.answer_once_merges_are_read(project);
    }

    async fn take_batch(&mut self, batch: WatcherBatch) {
        let worktrees: Vec<PathBuf> = self
            .rows
            .values()
            .map(|row| row.real_folder.clone())
            .collect();
        let git_directories: Vec<PathBuf> = self
            .projects
            .values()
            .filter_map(|project| project.common.clone())
            .collect();
        let changed: Vec<PathBuf> = match batch {
            WatcherBatch::Changed(paths) => reported_paths(&paths, &worktrees, &git_directories),
            WatcherBatch::Everything => worktrees.into_iter().chain(git_directories).collect(),
        };
        self.counters
            .note_file_events(changed.iter().collect::<HashSet<_>>().len());
        self.check_presence().await;
        self.read_moved_shared_settings().await;
        if changed.is_empty() {
            return;
        }
        let git_directories: HashMap<PathBuf, PathBuf> = self
            .projects
            .iter()
            .filter_map(|(folder, project)| Some((folder.clone(), project.common.clone()?)))
            .collect();
        let real_folders: Vec<&Path> = self
            .rows
            .values()
            .map(|row| row.real_folder.as_path())
            .collect();
        let targets = ChangeTargets::new(&changed, &git_directories, &real_folders);
        let moved: Vec<PathBuf> = targets
            .projects_with_git_directory_changes
            .iter()
            .cloned()
            .collect();
        self.check_records(moved).await;
        for row in self.rows.values() {
            if targets.projects_with_git_changes.contains(&row.project)
                || targets
                    .worktrees_with_ignore_rule_changes
                    .contains(&row.real_folder)
            {
                row.ignore.with(|verdicts| verdicts.forget_all());
            }
        }
        if self.order.is_frontmost {
            for project in &targets.projects_with_git_changes {
                self.ask_for_scan(project, true);
            }
        }
        self.report_files_changed(&targets);
        let wanted: Vec<PathBuf> = self.wanted_rows().collect();
        for folder in wanted {
            let row = &self.rows[&folder];
            if targets.projects_with_git_changes.contains(&row.project) {
                self.ask_for_read(&folder, Pending::Everything, true);
            } else if let Some(paths) = targets.file_changes_by_worktree.get(&row.real_folder) {
                self.ask_for_read(&folder, Pending::Paths(paths.clone()), true);
            }
        }
    }

    /// Ahead of the front and ignore guards: a file tab is often read beside
    /// the editor changing it, and a tracked file can sit under an ignored folder.
    fn report_files_changed(&mut self, targets: &ChangeTargets) {
        for (folder, row) in &self.rows {
            let paths = if targets.projects_with_git_changes.contains(&row.project) {
                None
            } else if let Some(paths) = targets.file_changes_by_worktree.get(&row.real_folder) {
                let embedded = targets
                    .embedded_repositories_with_git_changes
                    .get(&row.real_folder);
                Some(
                    paths
                        .iter()
                        .chain(embedded.into_iter().flatten())
                        .map(|path| path.to_string_lossy().into_owned())
                        .collect(),
                )
            } else {
                continue;
            };
            self.outbox.push(GitStateEvent::FilesChanged {
                worktree: folder.clone(),
                paths,
            });
        }
    }

    async fn check_records(&mut self, projects: Vec<PathBuf>) {
        let known: Vec<(PathBuf, PathBuf)> = projects
            .into_iter()
            .filter_map(|project| {
                let common = self.projects.get(&project)?.common.clone()?;
                Some((project, common))
            })
            .collect();
        let read = off_the_runtime(move || {
            known
                .into_iter()
                .map(|(project, common)| (project, WorktreeRecords::read(&common)))
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        for (project, records) in read {
            if let Some(watch) = self.projects.get_mut(&project)
                && watch.records != records
            {
                watch.records = records;
                self.outbox
                    .push(GitStateEvent::WorktreesChanged { project });
            }
        }
    }

    /// Another machine adding a worktree on a share raises no event here.
    async fn check_every_projects_records(&mut self) {
        let present = self.projects.iter().filter(|(_, watch)| !watch.is_missing);
        let projects = present.map(|(folder, _)| folder.clone()).collect();
        self.check_records(projects).await;
    }

    /// A project that comes back is a new folder, so its watches are armed
    /// again and its git directory found again.
    async fn check_presence(&mut self) {
        let folders: Vec<PathBuf> = self.projects.keys().cloned().collect();
        let presence = off_the_runtime(move || {
            folders
                .into_iter()
                .map(|folder| {
                    let is_missing = !folder.is_dir();
                    (folder, is_missing)
                })
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        let mut came_back = Vec::new();
        for (folder, is_missing) in presence {
            let Some(watch) = self.projects.get_mut(&folder) else {
                continue;
            };
            if is_missing != watch.is_missing {
                watch.is_missing = is_missing;
                self.outbox.push(GitStateEvent::ProjectPresence {
                    project: folder.clone(),
                    is_missing,
                });
                if !is_missing {
                    came_back.push(folder);
                }
            }
        }
        if came_back.is_empty() {
            return;
        }
        for project in came_back {
            self.find_git_directory(project, false);
        }
        if let Some(watcher) = &self.watcher {
            watcher.watch_only(&[], &[]).await;
        }
        self.arm_watcher().await;
    }

    /// Whatever is in front: a question up about a file must go as the file
    /// does. A missing project keeps what was last read.
    async fn read_moved_shared_settings(&mut self) {
        let last_read: Vec<(PathBuf, Option<SharedSettingsStamp>)> = self
            .projects
            .iter()
            .filter(|(_, project)| !project.is_missing)
            .map(|(folder, project)| (folder.clone(), project.shared_settings_stamp.clone()))
            .collect();
        let moved = off_the_runtime(move || {
            let home = dirs::home_dir();
            last_read
                .into_iter()
                .filter_map(|(folder, stamp)| {
                    read_if_moved(folder, stamp.as_ref(), home.as_deref())
                })
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        for MovedSharedSettings {
            project,
            stamp,
            reading,
        } in moved
        {
            if let Some(watch) = self.projects.get_mut(&project) {
                watch.shared_settings_stamp = Some(stamp);
                self.outbox
                    .push(GitStateEvent::SharedSettings { project, reading });
            }
        }
    }

    /// Answered by `finish_git_directory`, or by nothing where none is found
    /// and `only_if_found`.
    fn find_git_directory(&self, project: PathBuf, only_if_found: bool) {
        let Some(git) = self.git.clone() else {
            return;
        };
        let finished = self.finished.clone();
        tokio::spawn(async move {
            let named = project.clone();
            let real_folder = off_the_runtime(move || std::fs::canonicalize(named).ok())
                .await
                .flatten();
            let common = match &real_folder {
                Some(folder) => common_git_directory(&git, folder).await,
                None => None,
            };
            if common.is_none() && only_if_found {
                return;
            }
            let records = read_records(common.clone()).await;
            let _watch_ended = finished.send(Finished::GitDirectory {
                project,
                real_folder,
                common,
                records,
            });
        });
    }

    /// A folder that stays while its `.git` goes or comes back is not missing,
    /// and a new `.git` is in no watched folder.
    async fn check_git_directories(&mut self) {
        let known: Vec<(PathBuf, PathBuf)> = self
            .projects
            .iter()
            .filter_map(|(folder, watch)| Some((folder.clone(), watch.common.clone()?)))
            .collect();
        let lost = off_the_runtime(move || {
            known
                .into_iter()
                .filter(|(_, common)| !common.is_dir())
                .map(|(folder, _)| folder)
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        for project in lost {
            if let Some(watch) = self.projects.get_mut(&project) {
                watch.common = None;
                watch.records = WorktreeRecords::default();
                self.outbox
                    .push(GitStateEvent::WorktreesChanged { project });
            }
        }
        for (folder, watch) in &self.projects {
            if watch.common.is_none() && !watch.is_missing {
                self.find_git_directory(folder.clone(), true);
            }
        }
    }

    async fn tick(&mut self) {
        self.ticks += 1;
        self.check_presence().await;
        self.read_moved_shared_settings().await;
        if self.ticks.is_multiple_of(TICKS_PER_ROUND) {
            // The global excludes file raises no event.
            self.forget_ignore_answers();
            self.check_git_directories().await;
            if self.order.is_frontmost {
                self.check_every_projects_records().await;
            }
            self.read_everything();
            return;
        }
        let shared: Vec<PathBuf> = self
            .wanted_rows()
            .filter(|folder| self.rows[folder].is_on_shared_volume)
            .collect();
        for folder in shared {
            self.ask_for_read(&folder, Pending::Everything, false);
        }
        // Waiting for the round would spread a fetch's re-asks over a quarter
        // of an hour.
        if self.merge_log.has_reads_left_over() {
            self.scan_every_project();
        }
    }
}

fn tips_of_worktrees(project: &WatchedProject, scan: &BranchScan) -> HashMap<String, String> {
    project
        .worktrees
        .iter()
        .filter_map(|worktree| {
            let branch = worktree.branch.as_ref()?;
            Some((branch.clone(), scan.tips.get(branch)?.clone()))
        })
        .collect()
}

/// Each badgeable worktree's branch and what its verdict rests on.
fn merge_bases(project: &WatchedProject, scan: &BranchScan) -> HashMap<String, MergeBasis> {
    let Some(base) = &scan.default_branch else {
        return HashMap::new();
    };
    project
        .worktrees
        .iter()
        .filter(|worktree| !worktree.is_primary && !worktree.is_bare)
        .filter_map(|worktree| worktree.branch.clone())
        .filter(|branch| *branch != base.name_without_remote)
        .filter_map(|branch| {
            let basis = MergeBasis {
                base: base.full_name.clone(),
                base_tip: base.tip.clone(),
                branch_tip: scan.tips.get(&branch)?.clone(),
                is_upstream_gone: scan.gone_upstreams.contains(&branch),
            };
            Some((branch, basis))
        })
        .collect()
}

/// Each folder's real path and whether it sits on a shared volume, off the
/// watch's task: a stalled mount would hold it until the mount timed out.
async fn resolve_folders(folders: Vec<PathBuf>) -> HashMap<PathBuf, (PathBuf, bool)> {
    off_the_runtime(move || {
        folders
            .into_iter()
            .map(|folder| {
                let real = std::fs::canonicalize(&folder).unwrap_or_else(|_| folder.clone());
                let is_shared = volume::is_on_shared_volume(&real);
                (folder, (real, is_shared))
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

/// File system work for the watch, on a blocking thread: a stalled mount would
/// otherwise hold its runtime thread, and every request served there.
async fn off_the_runtime<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    tokio::task::spawn_blocking(work).await.ok()
}

/// What git's records say now; none for a project with no git directory.
async fn read_records(common: Option<PathBuf>) -> WorktreeRecords {
    let Some(common) = common else {
        return WorktreeRecords::default();
    };
    off_the_runtime(move || WorktreeRecords::read(&common))
        .await
        .unwrap_or_default()
}

async fn sleep_until(wake: Option<Instant>) {
    if let Some(wake) = wake {
        tokio::time::sleep_until(wake).await;
    }
}

#[cfg(test)]
mod tests;
