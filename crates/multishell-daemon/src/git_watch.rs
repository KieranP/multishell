//! Each connection's watch over its worktrees' git state, read when files change and paced by what
//! reads cost. See docs/design/worktrees/watching-and-status-reads.md.

mod applied_order;
mod branch_scans;
mod change_routing;
mod folder_watcher;
mod ignore_verdicts;
mod merge_read_log;
mod merge_states;
mod order;
mod own_branches;
mod own_upstreams;
mod project_look;
mod shared_settings;
mod status_read_log;
mod status_reads;
mod volume;
mod watcher_arming;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use multishell_core::process_log::log_error;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_git::{
    BranchScan, FileMarks, MergeState, MergeVerdict, PublishedBranches, UntrackedLineMemo,
    WorktreeRecords, WorktreeStatus, merge_read_slots,
};
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::time::Instant;

use crate::debug_counts::DebugCounters;
use crate::installed_git::git_executable;
use crate::protocol::{Event, Frame};
use crate::timed_wait::sleep_until;
use change_routing::ChangeTargets;
use folder_watcher::reported_paths;
pub use folder_watcher::{FolderWatcher, WatcherBatch};
use ignore_verdicts::SharedIgnoreVerdicts;
use merge_read_log::{MERGE_READ_BUDGET, MergeReadLog};
use merge_states::MergeBasis;
pub use order::{GitStateEvent, GitWatchOrder, WatchedProject, WatchedWorktree};
pub use own_branches::ScannedBranches;
use own_branches::{OwnBranches, OwnBranchesRead};
use project_look::{FoundGitDirectory, LookScope, ProjectLook};
pub use shared_settings::SharedSettingsReading;
use shared_settings::SharedSettingsStamp;
use status_read_log::{ReadTicket, StatusReadLog, StatusReadPace};
use watcher_arming::{NewlyWatched, resolve_folder};

/// A burst of changes settles this long before git is asked.
const SETTLE: Duration = Duration::from_millis(250);
/// Presence is checked each tick, and a shared volume's worktrees read.
const TICK: Duration = Duration::from_secs(5);
/// Every twelfth tick, a minute, reads every wanted row: the backstop for
/// what no event reports.
const TICKS_PER_ROUND: u64 = 12;
/// Status reads at once across the watch.
const STATUS_READ_WIDTH: usize = 8;
/// Branch scans at once: one project after another was the round's longest
/// wait at ten projects, and every one at once a burst of git.
const SCAN_WIDTH: usize = 4;
/// A build sends one batch a file, and each taken alone matched every row and project again.
const MAXIMUM_BATCHES_TAKEN: usize = 4096;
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
}

impl GitWatchHandle {
    pub(crate) fn start(
        frames: mpsc::Sender<Frame>,
        counters: Arc<DebugCounters>,
    ) -> GitWatchHandle {
        let (commands, received) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut watch = GitWatch::new(frames, None, counters);
            watch.adopt_git(git_executable().await);
            watch.run(received).await;
        });
        GitWatchHandle(commands)
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn start_with_git(git: PathBuf, frames: mpsc::Sender<Frame>) -> GitWatchHandle {
        let (commands, received) = mpsc::unbounded_channel();
        let watch = GitWatch::new(frames, Some(git), Arc::default());
        tokio::spawn(watch.run(received));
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
    Paths(HashSet<PathBuf>),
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
    /// `None` until its volume answers.
    resolved: Option<ResolvedFolder>,
    /// Read only once the watcher is over it, or a change in between would go unseen.
    is_watched: bool,
    due: Option<ContinuousInstant>,
    pending: Pending,
    reported: Option<WorktreeStatus>,
    /// Those of `reported` without the base they are told with.
    own_marks: FileMarks,
    /// The branch a status last asked the app to list again for.
    reported_branch_mismatch: Option<Option<String>>,
    ignore: SharedIgnoreVerdicts,
}

impl Row {
    fn real_folder(&self) -> Option<&Path> {
        self.resolved.as_ref().map(|it| it.real_folder.as_path())
    }

    fn is_on_shared_volume(&self) -> bool {
        self.resolved
            .as_ref()
            .is_some_and(|it| it.is_on_shared_volume)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ResolvedFolder {
    real_folder: PathBuf,
    is_on_shared_volume: bool,
}

#[derive(Default)]
struct ProjectWatch {
    order: WatchedProject,
    real_folder: Option<PathBuf>,
    common: Option<PathBuf>,
    is_missing: bool,
    has_been_looked_at: bool,
    is_being_looked_at: bool,
    /// What was asked for during the look under way.
    next_look: Option<LookScope>,
    /// Scanned only once the watcher is over it, as a row is.
    is_watched: bool,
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
    own_branches: OwnBranches,
}

impl ProjectWatch {
    /// Its reads wait for the look under way: on a mount that has stopped answering, each would
    /// keep one of the slots every project reads with.
    fn holds_reads(&self) -> bool {
        self.is_being_looked_at || !self.is_watched
    }

    fn keep(&mut self, found: FoundGitDirectory) {
        self.real_folder = found.real_folder;
        self.common = found.common;
        self.records = found.records;
    }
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
        scan: Option<Box<(BranchScan, PublishedBranches)>>,
    },
    OwnBranches {
        project: PathBuf,
        read: OwnBranchesRead,
    },
    Merges {
        project: PathBuf,
        states: HashMap<String, (MergeState, MergeBasis)>,
        costs: HashMap<String, Duration>,
    },
    Look {
        project: PathBuf,
        look: Option<ProjectLook>,
    },
    Resolved {
        worktree: PathBuf,
        resolved: ResolvedFolder,
    },
    Armed(NewlyWatched),
}

struct GitWatch {
    git: Option<PathBuf>,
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
    resolve_folder: fn(&Path) -> ResolvedFolder,
    clock: fn() -> ContinuousInstant,
}

impl GitWatch {
    fn new(
        frames: mpsc::Sender<Frame>,
        git: Option<PathBuf>,
        counters: Arc<DebugCounters>,
    ) -> GitWatch {
        let (finished, finished_reads) = mpsc::unbounded_channel();
        GitWatch {
            git,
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
            resolve_folder,
            clock: ContinuousInstant::now,
        }
    }

    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Command>) {
        let (batch_sender, mut batches) = mpsc::unbounded_channel();
        let mut received = Vec::new();
        self.watcher = match FolderWatcher::start(batch_sender) {
            Ok(watcher) => Some(watcher),
            Err(error) => {
                log_error("starting the folder watch", &error);
                None
            }
        };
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
                    Some(Command::Order(order)) => self.apply_order(order),
                    Some(Command::ReadStatus { worktree, reply }) => self.force_read(&worktree, reply),
                    Some(Command::ReadBranches { project, reply }) => self.force_scan(&project, reply),
                    Some(Command::Fetched(project)) => {
                        if let Some(watch) = self.projects.get_mut(&project) {
                            watch.own_branches.note_fetch();
                        }
                    }
                    Some(Command::LookForGitAgain) => self.adopt_git(git_executable().await),
                },
                1.. = batches.recv_many(&mut received, MAXIMUM_BATCHES_TAKEN) => {
                    self.take_batch(WatcherBatch::merged(received.drain(..)));
                }
                Some(done) = finished.recv() => self.finish(done),
                _ = ticks.tick() => self.tick(),
                () = sleep_until(wake) => self.start_due_work(),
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
        let had_git = self.git.replace(git).is_some();
        if !had_git {
            self.look_at_every_project(LookScope {
                finds_git_directory: true,
                ..LookScope::default()
            });
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        let now = (self.clock)();
        let rows = self
            .rows
            .values()
            .filter(|row| !self.holds_read(row))
            .filter_map(|row| Some(Instant::from_std(row.due?.timer_deadline(now))));
        let scans = self
            .projects
            .values()
            .filter(|project| !project.holds_reads())
            .filter_map(|project| project.scan_due);
        rows.chain(scans).min()
    }

    fn holds_read(&self, row: &Row) -> bool {
        let project = self.projects.get(&row.project);
        !row.is_watched || project.is_some_and(ProjectWatch::holds_reads)
    }

    fn read_everything(&mut self) {
        let wanted: Vec<PathBuf> = self.wanted_rows().collect();
        for folder in wanted {
            self.ask_for_read(&folder, Pending::Everything, false);
        }
        self.scan_every_project();
    }

    fn start_due_work(&mut self) {
        let now = (self.clock)();
        let due_rows: Vec<PathBuf> = self
            .rows
            .iter()
            .filter(|(_, row)| row.due.is_some_and(|due| due <= now) && !self.holds_read(row))
            .map(|(folder, _)| folder.clone())
            .collect();
        for folder in due_rows {
            let may_read = self.may_read(&folder);
            let Some(row) = self.rows.get_mut(&folder) else {
                continue;
            };
            row.due = None;
            if !may_read {
                row.pending = Pending::Nothing;
                continue;
            }
            if self.log.is_reading(&folder) {
                continue;
            }
            // A read forced meanwhile moved the pace on, so this one waits again.
            if !self.log.is_due(&folder, now) {
                row.due = self.log.next_due(&folder);
                continue;
            }
            let pending = std::mem::take(&mut row.pending);
            if pending != Pending::Nothing {
                self.start_read(&folder, pending, None);
            }
        }
        let now = Instant::now();
        let due_scans: Vec<PathBuf> = self
            .projects
            .iter()
            .filter(|(_, project)| {
                project.scan_due.is_some_and(|due| due <= now) && !project.holds_reads()
            })
            .map(|(folder, _)| folder.clone())
            .collect();
        for project in due_scans {
            self.start_scan(&project);
        }
    }

    fn finish(&mut self, finished: Finished) {
        match finished {
            Finished::Status {
                worktree,
                ticket,
                read,
                reply,
            } => self.finish_read(&worktree, &ticket, read, reply),
            Finished::Scan { project, scan } => {
                self.finish_scan(&project, scan.map(|scan| *scan));
            }
            Finished::OwnBranches { project, read } => self.take_own_branches(&project, read),
            Finished::Merges {
                project,
                states,
                costs,
            } => self.finish_merges(&project, states, costs),
            Finished::Look { project, look } => self.finish_look(&project, look),
            Finished::Resolved { worktree, resolved } => {
                if let Some(row) = self.rows.get_mut(&worktree) {
                    row.resolved = Some(resolved);
                    self.arm_watcher(NewlyWatched {
                        worktrees: vec![worktree],
                        ..NewlyWatched::default()
                    });
                }
            }
            Finished::Armed(newly_watched) => self.finish_arming(&newly_watched),
        }
    }

    fn take_batch(&mut self, batch: WatcherBatch) {
        let worktrees: Vec<PathBuf> = self
            .rows
            .values()
            .filter_map(|row| Some(row.real_folder()?.to_path_buf()))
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
        if changed.is_empty() {
            self.look_at_every_project(LookScope::default());
            return;
        }
        let git_directories: HashMap<PathBuf, PathBuf> = self
            .projects
            .iter()
            .filter_map(|(folder, project)| Some((folder.clone(), project.common.clone()?)))
            .collect();
        let real_folders: Vec<&Path> = self.rows.values().filter_map(Row::real_folder).collect();
        let targets = ChangeTargets::new(&changed, &git_directories, &real_folders);
        for project in self.projects.keys().cloned().collect::<Vec<_>>() {
            self.ask_for_look(
                &project,
                LookScope {
                    compares_records: targets
                        .projects_with_git_directory_changes
                        .contains(&project),
                    ..LookScope::default()
                },
            );
        }
        for row in self.rows.values() {
            if targets.projects_with_git_changes.contains(&row.project)
                || row.real_folder().is_some_and(|folder| {
                    targets.worktrees_with_ignore_rule_changes.contains(folder)
                })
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
            } else if let Some(paths) = file_changes_in(&targets, row) {
                self.ask_for_read(
                    &folder,
                    Pending::Paths(paths.iter().cloned().collect()),
                    true,
                );
            }
        }
    }

    /// Ahead of the front and ignore guards: a file tab is often read beside
    /// the editor changing it, and a tracked file can sit under an ignored folder.
    fn report_files_changed(&mut self, targets: &ChangeTargets) {
        for (folder, row) in &self.rows {
            let paths = if targets.projects_with_git_changes.contains(&row.project) {
                None
            } else if let Some(paths) = file_changes_in(targets, row) {
                let embedded = row
                    .real_folder()
                    .and_then(|it| targets.embedded_repositories_with_git_changes.get(it));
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

    fn tick(&mut self) {
        self.ticks += 1;
        let is_round = self.ticks.is_multiple_of(TICKS_PER_ROUND);
        self.look_at_every_project(LookScope {
            // A folder can stay while its `.git` goes, and a new one is in no watched folder.
            checks_git_directory: is_round,
            compares_records: is_round && self.order.is_frontmost,
            ..LookScope::default()
        });
        if is_round {
            // The global excludes file raises no event.
            self.forget_ignore_answers();
            self.read_everything();
            return;
        }
        let shared: Vec<PathBuf> = self
            .wanted_rows()
            .filter(|folder| self.rows[folder].is_on_shared_volume())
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

fn file_changes_in<'a>(targets: &'a ChangeTargets, row: &Row) -> Option<&'a Vec<PathBuf>> {
    targets.file_changes_by_worktree.get(row.real_folder()?)
}

#[cfg(test)]
mod tests;
