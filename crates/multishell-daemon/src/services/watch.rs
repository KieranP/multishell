//! When each project's services are read: at their pace while a row is in view
//! and the app in front, and again as a branch is pushed. A task of its own, as
//! a hung tool would hold git's rounds. See Docs/design/services/reads.md.

mod ci_page_reads;
mod page_reads;
mod standing_in;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use multishell_core::shared::files_panel::ServicePage;
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::time::{Instant, MissedTickBehavior};

use super::branch_matching::{ServiceAnswers, match_branches, merged_head_questions};
use super::ci_run::CiRun;
use super::circleci;
use super::has_not_passed;
use super::installed_tools::InstalledTools;
use super::merged_heads::MergedHeads;
use super::own_upstreams::{ReflogAnswers, own_upstreams};
use super::project_read::ProjectRead;
use super::pull_request_merge::WriteNumber;
use super::pull_request_writes::PullRequestWrites;
use super::readings::ProjectServices;
use super::stand_in::ServiceStandIn;
use crate::git::{BranchUpstream, ChangesPastHead, PublishedBranches, has_changes_past_head};
use crate::git_watch::{GitStateEvent, GitWatchOrder, WatchedPanel, WatchedProject};
use crate::login_environment::LoginEnvironment;
use crate::protocol::{Event, Frame};
use ci_page_reads::{CiPagePart, CiPageRead};
use page_reads::{PagePart, PageRead};
use standing_in::ToolChange;

/// Projects the pace reads at once.
const READ_WIDTH: usize = 4;
/// Every twelfth tick, a minute, the tools are looked for again.
const TICKS_PER_TOOL_SEARCH: u64 = 12;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ServicePace {
    pub(crate) tick: Duration,
    /// The longest anything happening on the host waits to be seen.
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

pub(crate) struct ServiceWatchSetup {
    /// `None` for this host's own login shell's.
    pub(crate) environment: Option<Arc<LoginEnvironment>>,
    pub(crate) pace: ServicePace,
    pub(crate) writes: PullRequestWrites,
    /// What the connection's app asked for before it ordered a watch.
    pub(crate) stand_in: Option<Arc<ServiceStandIn>>,
}

impl Default for ServiceWatchSetup {
    fn default() -> ServiceWatchSetup {
        ServiceWatchSetup {
            environment: None,
            pace: ServicePace::STANDARD,
            writes: PullRequestWrites::default(),
            stand_in: None,
        }
    }
}

pub(crate) fn environment_finding_no_tool() -> LoginEnvironment {
    LoginEnvironment {
        shell: PathBuf::from("/bin/sh"),
        variables: HashMap::new(),
        fallback_reason: None,
    }
}

/// The branches worktrees have out, as a scan of the project's refs found them.
pub(crate) struct ScannedBranches {
    pub(crate) trunk: String,
    pub(crate) published: PublishedBranches,
}

enum Command {
    Order(GitWatchOrder),
    AdoptGit(PathBuf),
    /// `None` where git could not read the refs.
    Scanned {
        project: PathBuf,
        branches: Option<ScannedBranches>,
    },
    Fetched(PathBuf),
    StandIn {
        stand_in: Option<Arc<ServiceStandIn>>,
        reply: oneshot::Sender<()>,
    },
}

/// The git watch's side of the services' own; dropped, the watch ends.
pub(crate) struct ServiceWatchHandle(mpsc::UnboundedSender<Command>);

impl ServiceWatchHandle {
    pub(crate) fn start(
        git: PathBuf,
        frames: mpsc::Sender<Frame>,
        setup: ServiceWatchSetup,
    ) -> ServiceWatchHandle {
        let (commands, received) = mpsc::unbounded_channel();
        let (finished, finished_work) = mpsc::unbounded_channel();
        let mut tools = InstalledTools::default();
        tools.stand_in(setup.stand_in);
        let watch = ServiceWatch {
            git,
            environment: setup.environment,
            pace: setup.pace,
            began_after_write: setup.writes.next_number(),
            writes: setup.writes,
            frames,
            outbox: Vec::new(),
            is_frontmost: false,
            projects: HashMap::new(),
            panel: None,
            panel_settles_at: None,
            page_reads: HashMap::new(),
            ci_page_reads: HashMap::new(),
            tools,
            is_finding_tools: false,
            tool_change: None,
            askers_to_answer: Vec::new(),
            finished,
            read_slots: Arc::new(Semaphore::new(READ_WIDTH)),
            ticks: 0,
        };
        tokio::spawn(watch.run(received, finished_work));
        ServiceWatchHandle(commands)
    }

    pub(crate) fn order(&self, order: GitWatchOrder) {
        let _watch_ended = self.0.send(Command::Order(order));
    }

    /// For the reads begun after it.
    pub(crate) fn adopt_git(&self, git: PathBuf) {
        let _watch_ended = self.0.send(Command::AdoptGit(git));
    }

    pub(crate) fn scanned(&self, project: PathBuf, branches: Option<ScannedBranches>) {
        let _watch_ended = self.0.send(Command::Scanned { project, branches });
    }

    /// The scan after a fetch is followed by a read, whether or not it moved a branch.
    pub(crate) fn fetched(&self, project: PathBuf) {
        let _watch_ended = self.0.send(Command::Fetched(project));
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

#[derive(Default)]
struct ProjectWatch {
    order: WatchedProject,
    trunk: String,
    /// Nothing is read before it, as what was pushed is not known.
    has_scanned: bool,
    /// The newest scan's own number: an older one's reflog reads are dropped.
    scans: u64,
    reflogs: ReflogAnswers,
    /// Each by the local branch a worktree has out.
    upstreams: HashMap<String, BranchUpstream>,
    tips: HashMap<String, String>,
    answers: ServiceAnswers,
    merged_heads: MergedHeads,
    /// Moves as its tools or integrations do, which what was asked before predates.
    generation: u64,
    /// That of the last read to end in the generation it began in, failed or not.
    answered_generation: Option<u64>,
    /// `None` where it is due however recent the last read.
    asked_at: Option<SystemTime>,
    is_reading: bool,
    /// Asked for during a read; `true` where the pull requests are wanted too.
    reads_again: Option<bool>,
    settles_at: Option<Instant>,
    /// Read at the shorter pace of a return, once its next scan is in.
    came_to_front: bool,
    was_fetched: bool,
    /// Those a read under way is sure to show, `None` where it may miss one.
    reading_through: Option<WriteNumber>,
    writes_read_through: WriteNumber,
    last_write_read_after: Option<WriteNumber>,
    reported: Option<ProjectServices>,
}

impl ProjectWatch {
    fn is_in_view(&self) -> bool {
        self.order.worktrees.iter().any(|it| it.is_in_view)
    }

    fn is_due(&self, pace: Duration) -> bool {
        !self.is_reading
            && self
                .asked_at
                .is_none_or(|asked| !has_not_passed(pace, asked, SystemTime::now()))
    }

    fn has_shown_run_under_way(&self) -> bool {
        let shown_branches = self
            .order
            .worktrees
            .iter()
            .filter(|it| it.is_in_view)
            .filter_map(|it| it.branch.as_ref());
        let reported = self.reported.as_ref();
        shown_branches
            .filter_map(|branch| reported?.branches.get(branch)?.ci_run.as_ref())
            .any(CiRun::is_under_way)
    }

    fn upstreams_where(&self, holds: impl Fn(&str) -> bool) -> Vec<BranchUpstream> {
        self.upstreams
            .iter()
            .filter(|(branch, _)| holds(branch))
            .map(|(_, upstream)| upstream.clone())
            .collect()
    }

    fn shown_upstreams(&self) -> Vec<BranchUpstream> {
        self.upstreams_where(|branch| {
            self.order
                .worktrees
                .iter()
                .any(|it| it.is_in_view && it.branch.as_deref() == Some(branch))
        })
    }
}

enum Finished {
    Tools(InstalledTools),
    CircleCiCheck {
        executable: PathBuf,
        can_read: bool,
    },
    Upstreams {
        project: PathBuf,
        scan: u64,
        upstreams: HashMap<String, BranchUpstream>,
        reflogs: ReflogAnswers,
    },
    MergedHead {
        project: PathBuf,
        asked: ChangesPastHead,
        has_changes: Option<bool>,
    },
    Read {
        project: PathBuf,
        generation: u64,
        /// `None` where the project's folder is not there.
        answers: Option<Box<ServiceAnswers>>,
    },
    Page {
        project: PathBuf,
        worktree: PathBuf,
        generation: u64,
        part: PagePart,
    },
    CiPage {
        project: PathBuf,
        worktree: PathBuf,
        generation: u64,
        part: CiPagePart,
    },
}

struct ServiceWatch {
    git: PathBuf,
    /// `None` for this host's own, as its login shell last said it.
    environment: Option<Arc<LoginEnvironment>>,
    pace: ServicePace,
    writes: PullRequestWrites,
    /// Every read here began after it, and so after any a lost connection sent.
    began_after_write: WriteNumber,
    frames: mpsc::Sender<Frame>,
    outbox: Vec<GitStateEvent>,
    is_frontmost: bool,
    projects: HashMap<PathBuf, ProjectWatch>,
    panel: Option<WatchedPanel>,
    panel_settles_at: Option<Instant>,
    /// By worktree.
    page_reads: HashMap<PathBuf, PageRead>,
    /// By worktree.
    ci_page_reads: HashMap<PathBuf, CiPageRead>,
    tools: InstalledTools,
    is_finding_tools: bool,
    tool_change: Option<ToolChange>,
    /// Answered once the outbox is sent, so an asker has heard what moved.
    askers_to_answer: Vec<oneshot::Sender<()>>,
    finished: mpsc::UnboundedSender<Finished>,
    read_slots: Arc<Semaphore>,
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
                    Some(Command::AdoptGit(git)) => self.git = git,
                    Some(Command::Scanned { project, branches }) => {
                        self.take_scan(&project, branches);
                    }
                    Some(Command::Fetched(project)) => {
                        if let Some(watch) = self.projects.get_mut(&project) {
                            watch.was_fetched = true;
                        }
                    }
                    Some(Command::StandIn { stand_in, reply }) => self.stand_in(stand_in, reply),
                },
                Some(done) = finished.recv() => self.finish(done),
                Ok(()) = write_ends.changed() => self.read_after_writes(),
                _ = ticks.tick() => self.tick(),
                () = sleep_until(wake), if wake.is_some() => self.read_settled(),
            }
            self.end_tool_change_once_read();
            for event in std::mem::take(&mut self.outbox) {
                let sending = self.frames.send(Frame::Event(Event::GitState(event)));
                if sending.await.is_err() {
                    return;
                }
            }
            for asker in self.askers_to_answer.drain(..) {
                let _asker_gone = asker.send(());
            }
        }
    }

    fn apply_order(&mut self, order: GitWatchOrder) {
        let came_to_front = order.is_frontmost && !self.is_frontmost;
        self.is_frontmost = order.is_frontmost;
        let ordered: HashSet<&Path> = order
            .projects
            .iter()
            .map(|it| it.folder.as_path())
            .collect();
        self.projects
            .retain(|folder, _| ordered.contains(folder.as_path()));
        let mut turned_on = Vec::new();
        let mut is_any_new = false;
        for project in order.projects {
            let folder = project.folder.clone();
            is_any_new |= !self.projects.contains_key(&folder);
            let watch = self.projects.entry(folder.clone()).or_default();
            watch.came_to_front |= came_to_front;
            let was_enabled = std::mem::replace(&mut watch.order, project).integrations;
            let enabled = &watch.order.integrations;
            if was_enabled == *enabled {
                continue;
            }
            watch.generation += 1;
            if enabled.iter().any(|it| !was_enabled.contains(it)) {
                turned_on.push(folder.clone());
            }
            self.drop_answers_without_a_tool(&folder);
        }
        // A host's tool is told of for a project with every integration off too.
        if came_to_front || is_any_new || !turned_on.is_empty() {
            self.find_tools();
        }
        for folder in turned_on {
            self.read(&folder, true, ReadPlace::AtOnce);
        }
        let watched = self.projects.values().flat_map(|it| &it.order.worktrees);
        let watched: HashSet<&Path> = watched.map(|it| it.folder.as_path()).collect();
        self.page_reads
            .retain(|worktree, _| watched.contains(worktree.as_path()));
        self.ci_page_reads
            .retain(|worktree, _| watched.contains(worktree.as_path()));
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
            watch.answers.pull_requests = None;
        }
        if !has_circleci {
            watch.answers.ci_runs = None;
        }
        let worktrees = watch.order.worktrees.iter();
        let worktrees: Vec<PathBuf> = worktrees.map(|it| it.folder.clone()).collect();
        self.report(folder);
        for worktree in worktrees {
            if !has_gh {
                self.forget_page(&worktree);
            }
            if !has_circleci {
                self.forget_ci_page(&worktree);
            }
        }
    }

    fn take_scan(&mut self, folder: &Path, scanned: Option<ScannedBranches>) {
        let Some(watch) = self.projects.get_mut(folder) else {
            return;
        };
        watch.scans += 1;
        let Some(ScannedBranches { trunk, published }) = scanned else {
            let upstreams = watch.upstreams.clone();
            self.take_upstreams(folder, upstreams);
            return;
        };
        watch.trunk.clone_from(&trunk);
        watch.tips.clone_from(&published.tips);
        let made_here: HashSet<String> = watch
            .order
            .worktrees
            .iter()
            .filter(|it| it.is_in_worktree_folder)
            .filter_map(|it| it.branch.clone())
            .collect();
        let (scan, mut reflogs) = (watch.scans, watch.reflogs.clone());
        let (git, project) = (self.git.clone(), folder.to_path_buf());
        let finished = self.finished.clone();
        tokio::spawn(async move {
            let upstreams =
                own_upstreams(&git, &project, published, &trunk, &made_here, &mut reflogs).await;
            let _watch_ended = finished.send(Finished::Upstreams {
                project,
                scan,
                upstreams,
                reflogs,
            });
        });
    }

    fn finish(&mut self, finished: Finished) {
        match finished {
            Finished::Tools(found) => self.take_tools(found),
            Finished::CircleCiCheck {
                executable,
                can_read,
            } => self.take_circleci_check(executable, can_read),
            Finished::Upstreams {
                project,
                scan,
                upstreams,
                reflogs,
            } => {
                let Some(watch) = self.projects.get_mut(&project) else {
                    return;
                };
                watch.reflogs = reflogs;
                if watch.scans == scan {
                    self.take_upstreams(&project, upstreams);
                }
            }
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
            Finished::Page {
                project,
                worktree,
                generation,
                part,
            } => {
                if matches!(part, PagePart::Ended) {
                    self.note_page_read(&project, &worktree, ServicePage::PullRequest, generation);
                }
                self.take_page_part(&project, &worktree, generation, part);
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
        let (git, project) = (self.git.clone(), folder.to_path_buf());
        let finished = self.finished.clone();
        tokio::spawn(async move {
            for asked in questions {
                let has_changes = has_changes_past_head(&git, &project, &asked).await;
                let _watch_ended = finished.send(Finished::MergedHead {
                    project: project.clone(),
                    asked,
                    has_changes,
                });
            }
        });
    }

    /// A push is what a run starts on, so a moved upstream is read again.
    fn take_upstreams(&mut self, folder: &Path, upstreams: HashMap<String, BranchUpstream>) {
        let Some(watch) = self.projects.get_mut(folder) else {
            return;
        };
        let has_moved = watch.upstreams != upstreams;
        watch.upstreams = upstreams;
        watch.has_scanned = true;
        let pace = match std::mem::take(&mut watch.came_to_front) {
            true => self.pace.activation,
            false => self.pace.poll,
        };
        let was_fetched = std::mem::take(&mut watch.was_fetched);
        let wants_read = was_fetched || (has_moved && watch.asked_at.is_some());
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
        let shown_writes = self.writes.shown_by_read_begun_now(folder);
        watch.reading_through = shown_writes.map(|it| it.max(self.began_after_write));
        let read = ProjectRead {
            git: self.git.clone(),
            project: folder.to_path_buf(),
            worktrees: watch
                .order
                .worktrees
                .iter()
                .map(|it| it.folder.clone())
                .collect(),
            tools,
            upstreams: watch.upstreams_where(|_| true),
            shown_upstreams: watch.shown_upstreams(),
            trunk: watch.trunk.clone(),
            reads_pull_requests,
            previous: watch.answers.clone(),
        };
        let (project, generation) = (folder.to_path_buf(), watch.generation);
        let (finished, slots) = (self.finished.clone(), self.read_slots.clone());
        tokio::spawn(async move {
            let _slot = match place {
                ReadPlace::InTurn => slots.acquire_owned().await.ok(),
                ReadPlace::AtOnce => None,
            };
            let answers = read.run().await.map(Box::new);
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
        answers: Option<Box<ServiceAnswers>>,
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
                watch.answers = *answers;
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
                SystemTime::now(),
            )
        };
        if watch
            .reported
            .as_ref()
            .is_some_and(|it| says_the_same(it, &services))
        {
            return;
        }
        watch.reported = Some(services.clone());
        self.outbox.push(GitStateEvent::Services {
            project: folder.to_path_buf(),
            services,
        });
    }

    fn find_tools(&mut self) {
        if self.is_finding_tools || self.projects.is_empty() {
            return;
        }
        self.is_finding_tools = true;
        let (environment, finished) = (self.environment.clone(), self.finished.clone());
        tokio::spawn(async move {
            let environment = match environment {
                Some(environment) => environment,
                None => LoginEnvironment::of_this_host().await,
            };
            let finding = tokio::task::spawn_blocking(move || InstalledTools::find(environment));
            let found = finding.await.unwrap_or_default();
            let _watch_ended = finished.send(Finished::Tools(found));
        });
    }

    fn take_tools(&mut self, found: InstalledTools) {
        self.is_finding_tools = false;
        if !self.tools.replace_with(found) {
            return;
        }
        let folders: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for folder in &folders {
            if let Some(watch) = self.projects.get_mut(folder) {
                watch.generation += 1;
                // The last read asked the other tool alone, so the new one is due.
                watch.asked_at = None;
            }
            self.drop_answers_without_a_tool(folder);
        }
        self.check_circleci();
        self.poll();
    }

    /// Passed over until its version says it can read: a cold `circleci
    /// version` takes seconds, which the pull requests do not wait for.
    fn check_circleci(&self) {
        let Some((tool, executable)) = self.tools.unchecked_circleci() else {
            return;
        };
        let finished = self.finished.clone();
        tokio::spawn(async move {
            let can_read = circleci::can_read(&tool).await;
            let _watch_ended = finished.send(Finished::CircleCiCheck {
                executable,
                can_read,
            });
        });
    }

    /// Found able to read, its runs are read at once; the pull requests too
    /// where none answered yet and no read is asking for them.
    fn take_circleci_check(&mut self, executable: PathBuf, can_read: bool) {
        if !self.tools.record_check(executable, can_read) {
            return;
        }
        let folders: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for folder in &folders {
            self.report(folder);
        }
        let in_view: Vec<(PathBuf, bool)> = self
            .projects
            .iter()
            .filter(|(_, it)| it.is_in_view() && !it.came_to_front)
            .map(|(folder, it)| {
                let pull_requests = it.answers.pull_requests.as_ref();
                let has_answered = pull_requests.is_some_and(|it| it.answered_at.is_some());
                (folder.clone(), !has_answered && !it.is_reading)
            })
            .collect();
        for (folder, reads_pull_requests) in in_view {
            self.read(&folder, reads_pull_requests, ReadPlace::InTurn);
        }
    }
}

/// Whether a read waits for one of the few the pace runs at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadPlace {
    InTurn,
    AtOnce,
}

/// Bar how old each answer is, which time alone moves.
fn says_the_same(a: &ProjectServices, b: &ProjectServices) -> bool {
    let ageless = |services: &ProjectServices| {
        let mut services = services.clone();
        for branch in services.branches.values_mut() {
            if let Some(problem) = &mut branch.read_problem {
                problem.answer_age = None;
            }
        }
        services
    };
    ageless(a) == ageless(b)
}

async fn sleep_until(wake: Option<Instant>) {
    if let Some(wake) = wake {
        tokio::time::sleep_until(wake).await;
    }
}

#[cfg(test)]
mod tests;
