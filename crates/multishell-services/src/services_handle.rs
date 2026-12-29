//! The app's own side of the services: every `gh` and `circleci` runs on this
//! machine, wherever the project is. See docs/develop/services.md.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use multishell_core::model::project::HostName;
use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::{CheckedOutBranches, Client, LoginEnvironment};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot, watch};

use super::check_logs::{CheckLog, read_check_logs};
use super::checkouts::{MachineFolder, Repositories};
use super::host_clients::HostClients;
use super::installed_tools::ToolSource;
use super::pull_request::PullRequest;
use super::pull_request_checks::PullRequestCheck;
use super::pull_request_merge::{MergeOptions, PullRequestWrite, PullRequestWriteEnd};
use super::pull_request_page_read_once::{PullRequestPageParts, read_pull_request_page};
use super::pull_request_writes::{PullRequestWrites, read_merge_options, write_to_pull_request};
use super::readings::{PullRequestPageReading, ServiceReadFailure};
use super::service_order::{ServiceEvent, ServiceOrder};
use super::stand_in::ServiceStandIn;
use super::tool_statuses::{ServiceToolStatus, stand_in_statuses, tool_statuses};
use super::watch::{ServiceWatchHandle, ServiceWatchSetup};
use super::web_page::{ServiceWebPage, find_web_page};

/// Events held for the app before the reads wait for it.
const EVENTS_QUEUED: usize = 64;

/// Each answer comes from a task of its own, so a merge is sent even once the window that
/// asked is gone. One the runtime lost reads as a tool that did not run.
#[derive(Clone)]
pub struct ServicesHandle {
    runtime: Handle,
    watch: ServiceWatchHandle,
    hosts: HostClients,
    repositories: Repositories,
    /// `None` for this machine's own login shell's.
    environment: Option<Arc<LoginEnvironment>>,
    writes: PullRequestWrites,
    /// Past which nothing starts `gh` or `circleci`.
    stand_in: Arc<Mutex<Option<Arc<ServiceStandIn>>>>,
}

impl ServicesHandle {
    /// With the tools a terminal on this machine finds.
    pub fn start(runtime: Handle) -> (ServicesHandle, mpsc::Receiver<ServiceEvent>) {
        ServicesHandle::start_with(None, runtime)
    }

    /// For a test, which is not to run the account's own tools.
    #[cfg(feature = "test-support")]
    pub fn start_finding_no_tool(
        runtime: Handle,
    ) -> (ServicesHandle, mpsc::Receiver<ServiceEvent>) {
        let environment = Arc::new(LoginEnvironment::finding_no_tool());
        ServicesHandle::start_with(Some(environment), runtime)
    }

    fn start_with(
        environment: Option<Arc<LoginEnvironment>>,
        runtime: Handle,
    ) -> (ServicesHandle, mpsc::Receiver<ServiceEvent>) {
        let hosts = HostClients::default();
        let repositories = Repositories::new(Arc::new(hosts.clone()));
        let (events, received) = mpsc::channel(EVENTS_QUEUED);
        let setup = ServiceWatchSetup {
            environment: environment.clone().map(|it| watch::channel(it).1),
            ..ServiceWatchSetup::default()
        };
        let writes = setup.writes.clone();
        let watch = {
            let _entered = runtime.enter();
            ServiceWatchHandle::start(repositories.clone(), events, setup)
        };
        let handle = ServicesHandle {
            runtime,
            watch,
            hosts,
            repositories,
            environment,
            writes,
            stand_in: Arc::default(),
        };
        (handle, received)
    }

    /// The daemon of `host`, `None` for this machine's, answers for its projects
    /// until it goes; what it said of them stands after.
    pub fn host_connected(&self, host: Option<HostName>, client: Client) {
        self.hosts.connected(host, client);
    }

    pub fn order(&self, order: ServiceOrder) {
        self.watch.order(order);
    }

    /// What a `GitStateEvent::ServiceBranches` said, of a project in the last order.
    pub fn scanned(
        &self,
        project: PathBuf,
        branches: Option<CheckedOutBranches>,
        follows_fetch: bool,
    ) {
        self.watch.scanned(project, branches, follows_fetch);
    }

    /// For once this machine's login shell has answered again: a read under way
    /// with the variables it gave before is dropped where any has changed.
    pub fn look_for_tools_again(&self) {
        self.watch.look_for_tools_again();
    }

    /// Answers for `gh` and `circleci`, `None` handing back to the tools; ends
    /// once the projects in view are read again and their events sent.
    pub fn stand_in(&self, stand_in: Option<ServiceStandIn>) -> impl Future<Output = ()> + use<> {
        let (reply, answer) = oneshot::channel();
        {
            let mut held = self.held_stand_in();
            *held = stand_in.map(Arc::new);
            self.watch.stand_in(held.clone(), reply);
        }
        async move {
            let _watch_ended = answer.await;
        }
    }

    pub fn is_stood_in_for(&self) -> bool {
        self.held_stand_in().is_some()
    }

    /// Each tool asked of its service, so for a page opening and never a poll.
    pub fn tool_statuses(
        &self,
    ) -> impl Future<Output = Vec<(ServiceIntegration, ServiceToolStatus)>> + use<> {
        let source = self.tool_source();
        let asking = self.runtime.spawn(async move {
            match source.await {
                ToolSource::StandIn(_) => stand_in_statuses(),
                ToolSource::LoginShell(environment) => tool_statuses(environment).await,
            }
        });
        async move { asking.await.unwrap_or_default() }
    }

    /// The address of `page` for a worktree of `project`.
    pub fn find_web_page(
        &self,
        project: PathBuf,
        worktree: MachineFolder,
        page: ServiceWebPage,
    ) -> impl Future<Output = Result<String, ServiceReadFailure>> + use<> {
        let (source, repositories) = (self.tool_source(), self.repositories.clone());
        let finding = self.runtime.spawn(async move {
            let tools = source.await;
            find_web_page(&page, &project, &worktree, &repositories, tools).await
        });
        async move { finding.await.unwrap_or(Err(ServiceReadFailure::NotRun)) }
    }

    /// How the pull request at `pull_request_url` may be merged, and what would be written.
    pub fn read_merge_options(
        &self,
        project: MachineFolder,
        pull_request_url: String,
    ) -> impl Future<Output = Result<MergeOptions, ServiceReadFailure>> + use<> {
        let source = self.tool_source();
        let reading = self.runtime.spawn(async move {
            read_merge_options(project.runs_tools_in(), &pull_request_url, source.await).await
        });
        async move { reading.await.unwrap_or(Err(ServiceReadFailure::NotRun)) }
    }

    /// The parts asked for of what its page lists, read once now wherever the
    /// panel is, each with its answer or why not.
    pub fn read_pull_request_page(
        &self,
        worktree: MachineFolder,
        pull_request: PullRequest,
        parts: PullRequestPageParts,
    ) -> impl Future<Output = Result<PullRequestPageReading, ServiceReadFailure>> + use<> {
        let source = self.tool_source();
        let reading = self.runtime.spawn(async move {
            let runs_in = worktree.runs_tools_in();
            read_pull_request_page(runs_in, &pull_request, parts, source.await).await
        });
        async move { reading.await.map_err(|_| ServiceReadFailure::NotRun) }
    }

    /// The end of each check's log, in their order, of the pull request at
    /// `pull_request_url`.
    pub fn read_check_logs(
        &self,
        worktree: MachineFolder,
        pull_request_url: String,
        checks: Vec<PullRequestCheck>,
    ) -> impl Future<Output = Vec<CheckLog>> + use<> {
        let (source, asked) = (self.tool_source(), checks.len());
        let reading = self.runtime.spawn(async move {
            let runs_in = worktree.runs_tools_in();
            read_check_logs(runs_in, &pull_request_url, checks, source.await).await
        });
        async move {
            let lost = |_| vec![CheckLog::Failed(ServiceReadFailure::NotRun); asked];
            reading.await.unwrap_or_else(lost)
        }
    }

    /// Never sent again by itself: a merge cannot be undone.
    pub fn write_to_pull_request(
        &self,
        project: MachineFolder,
        pull_request_url: String,
        write: PullRequestWrite,
    ) -> impl Future<Output = PullRequestWriteEnd> + use<> {
        let (source, writes) = (self.tool_source(), self.writes.clone());
        let folder = project.folder.clone();
        let writing = self.runtime.spawn({
            let writes = writes.clone();
            async move {
                let tools = source.await;
                write_to_pull_request(&writes, &project, &pull_request_url, &write, tools).await
            }
        });
        async move {
            // The number it ended with as its task died, which the next list read reaches.
            let lost =
                |_| PullRequestWriteEnd::Unanswered(writes.last_ended(&folder).unwrap_or_default());
            writing.await.unwrap_or_else(lost)
        }
    }

    /// Whichever answers as it is called.
    fn tool_source(&self) -> impl Future<Output = ToolSource> + Send + use<> {
        let (stand_in, environment) = (self.held_stand_in().clone(), self.environment.clone());
        async move {
            match (stand_in, environment) {
                (Some(stand_in), _) => ToolSource::StandIn(stand_in),
                (None, Some(environment)) => ToolSource::LoginShell(environment),
                (None, None) => ToolSource::LoginShell(LoginEnvironment::of_this_host().await),
            }
        }
    }

    fn held_stand_in(&self) -> MutexGuard<'_, Option<Arc<ServiceStandIn>>> {
        self.stand_in.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests;
