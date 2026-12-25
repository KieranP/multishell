//! When each project's services are read. A task of its own, as a hung tool would hold git's
//! rounds. See docs/design/services/reads.md.

mod ci_page_reads;
mod project_watch;
mod pull_request_page_reads;
mod standing_in;
mod tool_search;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use multishell_core::model::project::HostName;
use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::{LoginEnvironment, ScannedBranches, sleep_until};
use multishell_git::ChangesPastHead;
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::time::{Instant, MissedTickBehavior};

use super::branch_matching::{ServiceAnswers, match_branches, merged_head_questions};
use super::checkouts::{MachineFolder, Repositories};
use super::installed_tools::InstalledTools;
use super::project_read::ProjectRead;
use super::pull_request_writes::PullRequestWrites;
use super::readings::ProjectServices;
use super::service_order::{ServiceEvent, ServiceOrder, ServicePanel};
use super::stand_in::ServiceStandIn;
use ci_page_reads::{CiPagePart, CiPageRead};
use project_watch::ProjectWatch;
use pull_request_page_reads::{PullRequestPagePart, PullRequestPageRead};
use standing_in::ToolChange;

/// Projects of one host the pace reads at once, so one that has stopped
/// answering holds up no other's.
const READ_WIDTH: usize = 4;
/// Every twelfth tick, a minute, the tools are looked for again.
const TICKS_PER_TOOL_SEARCH: u64 = 12;

#[derive(Clone, Copy, Debug)]
pub(super) struct ServicePace {
    pub(crate) tick: Duration,
    /// The longest anything happening on the service waits to be seen.
    pub(crate) poll: Duration,
    /// Where a shown run is under way, its end being the news.
    pub(crate) under_way: Duration,
    /// Since the last read, on a return to the front.
    pub(crate) activation: Duration,
    /// A burst of upstream moves becomes one read.
    pub(crate) settle: Duration,
}

impl ServicePace {
    const STANDARD: ServicePace = ServicePace {
        tick: Duration::from_secs(5),
        poll: Duration::from_secs(120),
        under_way: Duration::from_secs(60),
        activation: Duration::from_secs(30),
        settle: Duration::from_millis(250),
    };
}

pub(super) struct ServiceWatchSetup {
    /// `None` for this machine's own login shell's.
    pub(crate) environment: Option<Arc<LoginEnvironment>>,
    pub(crate) pace: ServicePace,
    pub(crate) writes: PullRequestWrites,
}

impl Default for ServiceWatchSetup {
    fn default() -> ServiceWatchSetup {
        ServiceWatchSetup {
            environment: None,
            pace: ServicePace::STANDARD,
            writes: PullRequestWrites::default(),
        }
    }
}

enum Command {
    Order(ServiceOrder),
    /// `None` where git could not read the refs.
    Scanned {
        project: PathBuf,
        branches: Option<ScannedBranches>,
        follows_fetch: bool,
    },
    StandIn {
        stand_in: Option<Arc<ServiceStandIn>>,
        reply: oneshot::Sender<()>,
    },
}

/// Dropped with its last clone, the watch ends.
#[derive(Clone)]
pub(super) struct ServiceWatchHandle(mpsc::UnboundedSender<Command>);

impl ServiceWatchHandle {
    pub(crate) fn start(
        repositories: Repositories,
        events: mpsc::Sender<ServiceEvent>,
        setup: ServiceWatchSetup,
    ) -> ServiceWatchHandle {
        let (commands, received) = mpsc::unbounded_channel();
        let (finished, finished_work) = mpsc::unbounded_channel();
        let watch = ServiceWatch {
            repositories,
            environment: setup.environment,
            pace: setup.pace,
            writes: setup.writes,
            events,
            outbox: Vec::new(),
            is_frontmost: false,
            projects: HashMap::new(),
            last_generation: 0,
            panel: None,
            panel_settles_at: None,
            pull_request_page_reads: HashMap::new(),
            ci_page_reads: HashMap::new(),
            tools: InstalledTools::default(),
            is_finding_tools: false,
            tool_change: None,
            askers_to_answer: Vec::new(),
            finished,
            read_slots: HashMap::new(),
            ticks: 0,
        };
        tokio::spawn(watch.run(received, finished_work));
        ServiceWatchHandle(commands)
    }

    pub(crate) fn order(&self, order: ServiceOrder) {
        let _watch_ended = self.0.send(Command::Order(order));
    }

    /// One that follows a fetch is followed by a read, whether or not it moved a branch.
    pub(crate) fn scanned(
        &self,
        project: PathBuf,
        branches: Option<ScannedBranches>,
        follows_fetch: bool,
    ) {
        let _watch_ended = self.0.send(Command::Scanned {
            project,
            branches,
            follows_fetch,
        });
    }

    /// A stand-in for both tools, or the tools back; `reply` comes once what is
    /// in view was read again and its events sent, whether the app is in front or not.
    pub(crate) fn stand_in(
        &self,
        stand_in: Option<Arc<ServiceStandIn>>,
        reply: oneshot::Sender<()>,
    ) {
        let _watch_ended = self.0.send(Command::StandIn { stand_in, reply });
    }
}

enum Finished {
    Tools(InstalledTools),
    CircleCiCheck {
        executable: PathBuf,
        can_read: bool,
    },
    MergedHead {
        project: PathBuf,
        asked: ChangesPastHead,
        has_changes: Option<bool>,
    },
    Read {
        project: PathBuf,
        generation: u64,
        /// `None` where nothing was asked, as `ProjectRead::run` says.
        answers: Option<Arc<ServiceAnswers>>,
    },
    PullRequestPage {
        project: PathBuf,
        worktree: PathBuf,
        generation: u64,
        part: PullRequestPagePart,
    },
    CiPage {
        project: PathBuf,
        worktree: PathBuf,
        generation: u64,
        part: CiPagePart,
    },
}

struct ServiceWatch {
    repositories: Repositories,
    /// `None` for this machine's own, as its login shell last said it.
    environment: Option<Arc<LoginEnvironment>>,
    pace: ServicePace,
    writes: PullRequestWrites,
    events: mpsc::Sender<ServiceEvent>,
    outbox: Vec<ServiceEvent>,
    is_frontmost: bool,
    projects: HashMap<PathBuf, ProjectWatch>,
    last_generation: u64,
    panel: Option<ServicePanel>,
    panel_settles_at: Option<Instant>,
    /// By worktree.
    pull_request_page_reads: HashMap<PathBuf, PullRequestPageRead>,
    /// By worktree.
    ci_page_reads: HashMap<PathBuf, CiPageRead>,
    tools: InstalledTools,
    is_finding_tools: bool,
    tool_change: Option<ToolChange>,
    /// Answered once the outbox is sent, so an asker has heard what moved.
    askers_to_answer: Vec<oneshot::Sender<()>>,
    finished: mpsc::UnboundedSender<Finished>,
    /// By host, `None` for this machine.
    read_slots: HashMap<Option<HostName>, Arc<Semaphore>>,
    ticks: u64,
}

impl ServiceWatch {
    async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<Command>,
        mut finished: mpsc::UnboundedReceiver<Finished>,
    ) {
        let mut ticks = tokio::time::interval_at(Instant::now() + self.pace.tick, self.pace.tick);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut write_ends = self.writes.ends();
        loop {
            let settling = self.projects.values().filter_map(|it| it.settles_at);
            let wake = settling.chain(self.panel_settles_at).min();
            tokio::select! {
                command = commands.recv() => match command {
                    None => break,
                    Some(Command::Order(order)) => self.apply_order(order),
                    Some(Command::Scanned { project, branches, follows_fetch }) => {
                        self.take_scan(&project, branches, follows_fetch);
                    }
                    Some(Command::StandIn { stand_in, reply }) => self.stand_in(stand_in, reply),
                },
                Some(done) = finished.recv() => self.finish(done),
                Ok(()) = write_ends.changed() => self.read_after_writes(),
                _ = ticks.tick() => self.tick(),
                () = sleep_until(wake) => self.read_settled(),
            }
            self.end_tool_change_once_read();
            for event in std::mem::take(&mut self.outbox) {
                if self.events.send(event).await.is_err() {
                    return;
                }
            }
            for asker in self.askers_to_answer.drain(..) {
                let _asker_gone = asker.send(());
            }
        }
    }

    fn apply_order(&mut self, order: ServiceOrder) {
        let came_to_front = order.is_frontmost && !self.is_frontmost;
        self.is_frontmost = order.is_frontmost;
        let ordered: HashSet<&Path> = order
            .projects
            .iter()
            .map(|it| it.place.folder.as_path())
            .collect();
        self.projects
            .retain(|folder, _| ordered.contains(folder.as_path()));
        self.repositories.forget_projects_but(&ordered);
        let hosts: HashSet<Option<HostName>> = order
            .projects
            .iter()
            .map(|it| it.place.host.clone())
            .collect();
        self.read_slots.retain(|host, _| hosts.contains(host));
        let mut turned_on = Vec::new();
        let mut is_any_new = false;
        for project in order.projects {
            let folder = project.place.folder.clone();
            is_any_new |= !self.projects.contains_key(&folder);
            let watch = self.projects.entry(folder.clone()).or_insert_with(|| {
                self.last_generation += 1;
                ProjectWatch::starting_at(self.last_generation)
            });
            watch.came_to_front |= came_to_front;
            let was_enabled = std::mem::replace(&mut watch.order, project).integrations;
            let enabled = &watch.order.integrations;
            if was_enabled == *enabled {
                continue;
            }
            self.last_generation += 1;
            watch.generation = self.last_generation;
            if enabled.iter().any(|it| !was_enabled.contains(it)) {
                turned_on.push(folder.clone());
            }
            self.drop_answers_without_a_tool(&folder);
        }
        // An installed tool is told of for a project with every integration off too.
        if came_to_front || is_any_new || !turned_on.is_empty() {
            self.find_tools();
        }
        for folder in turned_on {
            self.read(&folder, true, ReadPlace::AtOnce);
        }
        let watched = self.projects.values().flat_map(|it| &it.order.worktrees);
        let watched: HashSet<&Path> = watched.map(|it| it.folder.as_path()).collect();
        self.pull_request_page_reads
            .retain(|worktree, _| watched.contains(worktree.as_path()));
        self.ci_page_reads
            .retain(|worktree, _| watched.contains(worktree.as_path()));
        self.read_fronted_with_no_scan_to_come();
        self.take_panel(order.panel);
    }

    /// What a tool gone, or an integration turned off, had read goes at once.
    fn drop_answers_without_a_tool(&mut self, folder: &Path) {
        let Some(watch) = self.projects.get_mut(folder) else {
            return;
        };
        let tools = self.tools.for_project(&watch.order.integrations);
        let (has_gh, has_circleci) = (tools.gh.is_some(), tools.circleci.is_some());
        if !has_gh {
            Arc::make_mut(&mut watch.answers).pull_requests = None;
        }
        if !has_circleci {
            Arc::make_mut(&mut watch.answers).ci_runs = None;
        }
        let worktrees = watch.worktree_folders();
        self.report(folder);
        for worktree in worktrees {
            if !has_gh {
                self.forget_pull_request_page(&worktree);
            }
            if !has_circleci {
                self.forget_ci_page(&worktree);
            }
        }
    }

    /// A push is what a run starts on, so a moved upstream is read again.
    fn take_scan(&mut self, folder: &Path, scanned: Option<ScannedBranches>, follows_fetch: bool) {
        let Some(watch) = self.projects.get_mut(folder) else {
            return;
        };
        let mut has_moved = false;
        if let Some(scanned) = scanned {
            has_moved = watch.upstreams != scanned.upstreams;
            watch.trunk = scanned.trunk;
            watch.tips = scanned.tips;
            watch.upstreams = scanned.upstreams;
        }
        watch.has_scanned = true;
        let pace = match std::mem::take(&mut watch.came_to_front) {
            true => self.pace.activation,
            false => self.pace.poll,
        };
        let wants_read = follows_fetch || (has_moved && watch.asked_at.is_some());
        self.report(folder);
        self.ask_of_merged_heads(folder, false);
        if self.reads_where_due(folder, pace) || !wants_read {
            return;
        }
        let (is_frontmost, settle) = (self.is_frontmost, self.pace.settle);
        if let Some(watch) = self.projects.get_mut(folder) {
            if is_frontmost {
                watch.settles_at.get_or_insert(Instant::now() + settle);
            } else {
                watch.asked_at = None;
            }
        }
    }

    /// Asked for a project since taken away, though one may be watched at its folder again.
    fn is_of_a_past_watch(&self, project: &Path, generation: u64) -> bool {
        let watch = self.projects.get(project);
        watch.is_none_or(|it| generation < it.first_generation)
    }

    fn finish(&mut self, finished: Finished) {
        match finished {
            Finished::Read {
                project,
                generation,
                ..
            }
            | Finished::PullRequestPage {
                project,
                generation,
                ..
            }
            | Finished::CiPage {
                project,
                generation,
                ..
            } if self.is_of_a_past_watch(&project, generation) => {}
            Finished::Tools(found) => self.take_tools(found),
            Finished::CircleCiCheck {
                executable,
                can_read,
            } => self.take_circleci_check(executable, can_read),
            Finished::MergedHead {
                project,
                asked,
                has_changes,
            } => {
                let watch = self.projects.get_mut(&project);
                if watch.is_some_and(|it| it.merged_heads.take_answer(asked, has_changes)) {
                    self.report(&project);
                }
            }
            Finished::Read {
                project,
                generation,
                answers,
            } => self.take_answers(&project, generation, answers),
            Finished::PullRequestPage {
                project,
                worktree,
                generation,
                part,
            } => {
                if matches!(part, PullRequestPagePart::Ended) {
                    self.note_page_read(&project, &worktree, ServicePage::PullRequest, generation);
                }
                self.take_pull_request_page_part(&project, &worktree, generation, part);
            }
            Finished::CiPage {
                project,
                worktree,
                generation,
                part,
            } => {
                self.take_ci_page_part(&project, &worktree, generation, part);
                if self.has_read_ci_page(&worktree) {
                    self.note_page_read(&project, &worktree, ServicePage::CiRuns, generation);
                }
            }
        }
    }

    /// Each on its own, one at a time, as a question can patch many commits.
    fn ask_of_merged_heads(&mut self, folder: &Path, asks_again: bool) {
        let Some(watch) = self.projects.get_mut(folder) else {
            return;
        };
        let shown = merged_head_questions(&watch.answers, &watch.upstreams, &watch.tips);
        let questions = watch.merged_heads.take_questions(&shown, asks_again);
        if questions.is_empty() {
            return;
        }
        let checkouts = self.repositories.checkouts.clone();
        let MachineFolder { host, folder } = watch.order.place.clone();
        let finished = self.finished.clone();
        tokio::spawn(async move {
            for asked in questions {
                let host = host.as_deref();
                let asking = checkouts.has_changes_past_head(host, folder.clone(), asked.clone());
                let has_changes = asking.await;
                let _watch_ended = finished.send(Finished::MergedHead {
                    project: folder.clone(),
                    asked,
                    has_changes,
                });
            }
        });
    }

    fn read_settled(&mut self) {
        let now = Instant::now();
        let settled: Vec<PathBuf> = self
            .projects
            .iter()
            .filter(|(_, it)| it.settles_at.is_some_and(|due| due <= now))
            .map(|(folder, _)| folder.clone())
            .collect();
        for folder in settled {
            if let Some(watch) = self.projects.get_mut(&folder) {
                watch.settles_at = None;
            }
            self.read(&folder, true, ReadPlace::AtOnce);
        }
        self.read_settled_panel(now);
    }

    /// After a refusal too: it may have met a push, or a merge made elsewhere.
    fn read_after_writes(&mut self) {
        let mut written = Vec::new();
        for (folder, watch) in &mut self.projects {
            let last = self.writes.last_ended(folder);
            if last != std::mem::replace(&mut watch.last_write_read_after, last) {
                written.push(folder.clone());
            }
        }
        for folder in written {
            self.read(&folder, true, ReadPlace::AtOnce);
        }
    }

    fn tick(&mut self) {
        self.ticks += 1;
        if self.ticks.is_multiple_of(TICKS_PER_TOOL_SEARCH) && self.is_frontmost {
            self.find_tools();
        }
        self.poll();
    }

    fn poll(&mut self) {
        self.read_fronted_with_no_scan_to_come();
        // One just back in front waits for its scan, or the branches it finds
        // pushed would have it read twice.
        let waiting: Vec<PathBuf> = self
            .projects
            .iter()
            .filter(|(_, it)| it.has_scanned && !it.came_to_front)
            .map(|(folder, _)| folder.clone())
            .collect();
        for folder in waiting {
            self.reads_where_due(&folder, self.pace.poll);
        }
        self.read_shown_page_if_due();
    }

    /// Back in front with their host away, on what was last known of them.
    fn read_fronted_with_no_scan_to_come(&mut self) {
        let mut waiting = Vec::new();
        for (folder, watch) in &mut self.projects {
            let checkouts = &self.repositories.checkouts;
            let is_away = checkouts.is_away(watch.order.place.host.as_deref());
            if watch.has_scanned && watch.came_to_front && is_away {
                watch.came_to_front = false;
                waiting.push(folder.clone());
            }
        }
        for folder in waiting {
            self.reads_where_due(&folder, self.pace.activation);
        }
    }

    /// Whether it was due, and is now being read.
    fn reads_where_due(&mut self, folder: &Path, pace: Duration) -> bool {
        let Some(watch) = self.projects.get(folder) else {
            return false;
        };
        let pace = match watch.has_shown_run_under_way() {
            true => pace.min(self.pace.under_way),
            false => pace,
        };
        self.may_read()
            && watch.is_in_view()
            && watch.is_due(pace)
            && self.read(folder, true, ReadPlace::InTurn)
    }

    /// Whether a read began; behind another app it is left due, and during a
    /// read it follows that one.
    fn read(&mut self, folder: &Path, reads_pull_requests: bool, place: ReadPlace) -> bool {
        let may_read = self.may_read();
        let Some(watch) = self.projects.get_mut(folder) else {
            return false;
        };
        let tools = self.tools.for_project(&watch.order.integrations);
        // Never marked asked before there is a tool to ask, or finding one
        // would wait out a whole interval.
        if tools.is_empty() || !watch.has_scanned {
            return false;
        }
        if !may_read {
            watch.asked_at = None;
            return false;
        }
        if watch.is_reading {
            watch.reads_again = Some(watch.reads_again == Some(true) || reads_pull_requests);
            return false;
        }
        watch.is_reading = true;
        watch.asked_at = Some(SystemTime::now());
        watch.reading_through = self.writes.shown_by_read_begun_now(folder);
        let read = ProjectRead {
            repositories: self.repositories.clone(),
            project: watch.order.place.clone(),
            worktrees: watch.worktree_folders(),
            tools,
            upstreams: watch.upstreams_where(|_| true),
            shown_upstreams: watch.shown_upstreams(),
            trunk: watch.trunk.clone(),
            reads_pull_requests,
            previous: watch.answers.clone(),
        };
        let (project, generation) = (folder.to_path_buf(), watch.generation);
        let slots = self.read_slots.entry(watch.order.place.host.clone());
        let slots = slots.or_insert_with(|| Arc::new(Semaphore::new(READ_WIDTH)));
        let (finished, slots) = (self.finished.clone(), slots.clone());
        tokio::spawn(async move {
            let _slot = match place {
                ReadPlace::InTurn => slots.acquire_owned().await.ok(),
                ReadPlace::AtOnce => None,
            };
            let answers = read.run().await.map(Arc::new);
            let _watch_ended = finished.send(Finished::Read {
                project,
                generation,
                answers,
            });
        });
        true
    }

    fn take_answers(
        &mut self,
        folder: &Path,
        generation: u64,
        answers: Option<Arc<ServiceAnswers>>,
    ) {
        let Some(watch) = self.projects.get_mut(folder) else {
            return;
        };
        watch.is_reading = false;
        let mut reads_again = watch.reads_again.take();
        if watch.generation == generation {
            watch.answered_generation = Some(generation);
        }
        match answers {
            None => watch.asked_at = None,
            // Asked of tools or integrations it no longer has.
            Some(_) if watch.generation != generation => reads_again = Some(true),
            Some(answers) => {
                let answered_at = |it: &ServiceAnswers| it.pull_requests.as_ref()?.answered_at;
                let list_answered = answered_at(&answers) != answered_at(&watch.answers);
                if let Some(through) = watch.reading_through.filter(|_| list_answered) {
                    watch.writes_read_through = through;
                }
                watch.answers = answers;
                self.report(folder);
                self.ask_of_merged_heads(folder, true);
                self.read_shown_page_if_due();
            }
        }
        if let Some(reads_pull_requests) = reads_again {
            self.read(folder, reads_pull_requests, ReadPlace::AtOnce);
        }
    }

    fn report(&mut self, folder: &Path) {
        let Some(watch) = self.projects.get_mut(folder) else {
            return;
        };
        // The first scan's own report says what is known of every branch.
        if !watch.has_scanned {
            return;
        }
        let services = ProjectServices {
            is_pull_request_host_installed: self.tools.gh().is_some(),
            can_read_ci_runs: self.tools.can_read_ci_runs(),
            writes_read_through: watch.writes_read_through,
            ..match_branches(
                &watch.answers,
                &watch.upstreams,
                &watch.tips,
                &watch.merged_heads,
            )
        };
        if watch.reported.as_ref() == Some(&services) {
            return;
        }
        watch.reported = Some(services.clone());
        self.outbox.push(ServiceEvent::Services {
            project: folder.to_path_buf(),
            services,
        });
    }
}

/// Whether a read waits for one of the few the pace runs at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadPlace {
    InTurn,
    AtOnce,
}

#[cfg(test)]
mod tests;
