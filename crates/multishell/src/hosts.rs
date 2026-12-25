//! The machines whose terminals this app shows: this one, whose daemon runs inside the app, and
//! each host a project names, whose daemon is reached over ssh. See docs/design/remote-hosts.md.

mod closed_panes;
#[cfg(test)]
mod closed_panes_tests;

use multishell_core::model::worktree::WorktreeId;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use gpui::{App, AsyncApp, Global, Task};
use multishell_core::model::project::{Host, HostName, ProjectId};
use multishell_core::shared::system_words::system_words;
use multishell_daemon::helper_socket::{SocketFailure, SocketFailureKind};
use multishell_daemon::{
    BuildShelf, Client, ClientError, DaemonSetup, HostLink, HostStatus, InProcessDaemon,
    LaunchFileFailure, RemoteHost, StatePaths, keep_connected, ssh_on_path, start_in_process,
};
use multishell_services::{MachineFolder, ServiceEvent, ServiceStandIn, ServicesHandle};
use tokio::runtime::Handle;
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, watch};

use crate::alerts::alert;
use crate::app::log_error;
use crate::helper_hand_over::{own_folder_of_host_builds, own_helper};
use crate::workspace_state::{WorkspaceState, saved_workspace, yield_to_running_copy};
use crate::{
    agent_launch, agents, alert_words, editor_detection, git_state, settings, window_requests,
    workspace, worktrees,
};
pub(crate) use closed_panes::owe_close;
use closed_panes::{hosts_owed_closes, send_owed_closes};

/// Where no `ssh` is on the app's PATH, as a Mac app opened from the Finder
/// has only the system's.
const SYSTEM_SSH: &str = "/usr/bin/ssh";
/// A host no project names is let go of after this, time enough for a helper on
/// it to hear that its project was removed.
const FORGET_UNNAMED_AFTER: Duration = Duration::from_secs(2);

/// The daemon's connection tasks run on this runtime; the client's futures
/// await only channels, so GPUI's executor polls them directly.
pub(crate) struct Hosts {
    runtime: Runtime,
    local: Client,
    remotes: HashMap<HostName, HostLink>,
    builds: BuildShelf,
    /// Hosts whose answers to closes are being waited for.
    closing: HashSet<HostName>,
    /// Adds and removals under way on each host, which keep it though no project names it.
    work_under_way: HashMap<HostName, usize>,
    /// Hosts nothing names, each until its wait is over; work begun on one ends its wait.
    letting_go: HashMap<HostName, Task<()>>,
    services: ServicesHandle,
    /// Until the one who hears them takes them.
    service_events: Option<mpsc::Receiver<ServiceEvent>>,
}

impl Global for Hosts {}

/// A remote host's connection, as its project row shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HostState {
    Connecting,
    Installing,
    Connected,
    Unreachable(String),
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum HostsError {
    #[error("starting the async runtime: {}", system_words(.0))]
    Runtime(#[from] std::io::Error),
    #[error(transparent)]
    Daemon(#[from] ClientError),
}

impl Hosts {
    /// The local daemon serves the helper's socket and the window's requests;
    /// quitting stops it and its shell files, leaving a host's daemon running.
    pub(crate) fn start(cx: &mut App) -> Result<(), HostsError> {
        let runtime = daemon_runtime()?;
        let InProcessDaemon {
            client: local,
            socket_failure,
            launch_file_failure,
        } = runtime.block_on(start_in_process(daemon_setup(StatePaths::for_this_build())))?;
        tell_of_start_failures(socket_failure, launch_file_failure, cx);
        let requests = runtime.block_on(local.answer_window_requests())?;
        window_requests::answer_from(requests, local.clone(), None, cx);
        agents::hear_worktree_states(&local, cx);
        agent_launch::find_agents(None, &local, cx);
        editor_detection::find_editors(&local, cx);
        let quitting = local.clone();
        cx.on_app_quit(move |_| {
            let shut_down = quitting.shut_down();
            async move {
                if let Err(error) = shut_down.await {
                    log_error("shutting down this machine's terminal daemon", &error);
                }
            }
        })
        .detach();
        let (services, service_events) = ServicesHandle::start(runtime.handle().clone());
        services.host_connected(None, local.clone());
        cx.set_global(Hosts {
            runtime,
            local,
            remotes: HashMap::new(),
            builds: BuildShelf::new(own_helper(), own_folder_of_host_builds()),
            closing: HashSet::new(),
            work_under_way: HashMap::new(),
            letting_go: HashMap::new(),
            services,
            service_events: Some(service_events),
        });
        for host in hosts_owed_closes(cx) {
            Hosts::connect(&host, cx);
        }
        follow_named_hosts(cx);
        cx.observe_global::<WorkspaceState>(follow_named_hosts)
            .detach();
        Ok(())
    }

    /// A daemon with no socket and services with no tool, so no test reaches
    /// the account's own.
    #[cfg(test)]
    pub(crate) fn start_for_test(cx: &mut App) {
        let runtime = daemon_runtime().unwrap();
        let local = runtime
            .block_on(start_in_process(DaemonSetup::default()))
            .unwrap()
            .client;
        let (services, service_events) =
            ServicesHandle::start_finding_no_tool(runtime.handle().clone());
        services.host_connected(None, local.clone());
        cx.set_global(Hosts {
            runtime,
            local,
            remotes: HashMap::new(),
            builds: BuildShelf::new(None, None),
            closing: HashSet::new(),
            work_under_way: HashMap::new(),
            letting_go: HashMap::new(),
            services,
            service_events: Some(service_events),
        });
    }

    /// `host` as reached through `client`, with no ssh run.
    #[cfg(test)]
    pub(crate) fn connect_for_test(host: &str, client: Client, cx: &mut App) {
        let link = HostLink::standing_at(HostStatus::Connected(client));
        let remotes = &mut cx.global_mut::<Hosts>().remotes;
        remotes.insert(host.to_owned(), link);
    }

    /// `host` at each `status` in turn, with no ssh run, and let go of as any host is.
    #[cfg(test)]
    pub(crate) fn follow_for_test(host: &str, status: watch::Receiver<HostStatus>, cx: &mut App) {
        let link = HostLink::following(status.clone());
        let remotes = &mut cx.global_mut::<Hosts>().remotes;
        remotes.insert(host.to_owned(), link);
        follow_status(host.to_owned(), status, cx);
        cx.observe_global::<WorkspaceState>(follow_named_hosts)
            .detach();
    }

    /// For what needs a tokio runtime of its own accord, as a fetch over the network does.
    pub(crate) fn runtime(cx: &App) -> Option<Handle> {
        Some(cx.try_global::<Hosts>()?.runtime.handle().clone())
    }

    /// `None` for this machine when its daemon did not start, which `start`
    /// reported, and for a host not connected now.
    pub(crate) fn client(host: Option<&str>, cx: &App) -> Option<Client> {
        let hosts = cx.try_global::<Hosts>()?;
        let Some(host) = host else {
            return Some(hosts.local.clone());
        };
        connected_client(hosts.remotes.get(host)?)
    }

    /// As `client`, for a request whose failures are told as the daemon's own are.
    pub(crate) fn connected_client(host: Option<&str>, cx: &App) -> Result<Client, ClientError> {
        Hosts::client(host, cx).ok_or(ClientError::Disconnected)
    }

    /// As connected now: the host may have dropped and come back since the click `cx` followed.
    pub(crate) fn client_now(host: Option<&str>, cx: &mut AsyncApp) -> Result<Client, ClientError> {
        cx.update(|cx| Hosts::connected_client(host, cx))
    }

    /// Every other machine connected now.
    pub(crate) fn connected_remotes(cx: &App) -> Vec<(HostName, Client)> {
        cx.try_global::<Hosts>()
            .into_iter()
            .flat_map(|hosts| hosts.remotes.keys())
            .filter_map(|host| Some((host.clone(), Hosts::client(Some(host), cx)?)))
            .collect()
    }

    /// What reads and writes at GitHub and CircleCI, from this machine for a
    /// project on any; `None` where this machine's daemon did not start.
    pub(crate) fn services(cx: &App) -> Option<ServicesHandle> {
        Some(cx.try_global::<Hosts>()?.services.clone())
    }

    /// `debug services stand-in` and `clear`: ended once what is in view is read again.
    pub(crate) fn stand_in_services(
        stand_in: Option<ServiceStandIn>,
        cx: &App,
    ) -> impl Future<Output = ()> + use<> {
        let reading = Hosts::services(cx).map(|it| it.stand_in(stand_in));
        async move {
            if let Some(reading) = reading {
                reading.await;
            }
        }
    }

    /// `None` once taken.
    pub(crate) fn take_service_events(cx: &mut App) -> Option<mpsc::Receiver<ServiceEvent>> {
        cx.try_global::<Hosts>()?;
        cx.global_mut::<Hosts>().service_events.take()
    }

    pub(crate) fn are_services_stood_in_for(cx: &App) -> bool {
        cx.try_global::<Hosts>()
            .is_some_and(|hosts| hosts.services.is_stood_in_for())
    }

    /// The daemon of the host the project at `project` is on; `None` once it is off the list.
    pub(crate) fn of_project(project: &ProjectId, cx: &App) -> Option<Client> {
        Hosts::client(host_of_project(project, cx)?.remote_name(), cx)
    }

    /// The daemon of the host the worktree is on; `None` once it is off the list.
    pub(crate) fn of_worktree(worktree: &WorktreeId, cx: &App) -> Option<Client> {
        Hosts::of_project(&saved_workspace(cx)?.worktree(worktree)?.project_id, cx)
    }

    pub(crate) fn state_of(host: &str, cx: &App) -> Option<HostState> {
        let status = cx
            .try_global::<Hosts>()?
            .remotes
            .get(host)?
            .status
            .borrow()
            .clone();
        Some(match status {
            HostStatus::Connecting => HostState::Connecting,
            HostStatus::Installing => HostState::Installing,
            HostStatus::Connected(client) if client.is_closed() => HostState::Connecting,
            HostStatus::Connected(_) => HostState::Connected,
            HostStatus::Unreachable(reason) => HostState::Unreachable(reason),
        })
    }

    fn status_of(host: &str, cx: &App) -> Option<watch::Receiver<HostStatus>> {
        Some(cx.try_global::<Hosts>()?.remotes.get(host)?.status.clone())
    }

    /// Connects `host`, at once where it waits to try again, and keeps it: while a project is
    /// added, before any names it, or a worktree removed, whose project may go meanwhile.
    pub(crate) fn begin_work_on(host: &str, cx: &mut App) {
        if let Some(hosts) = cx.try_global::<Hosts>() {
            if let Some(link) = hosts.remotes.get(host) {
                link.try_now();
            }
            let count = hosts.work_under_way.get(host).copied().unwrap_or(0) + 1;
            let hosts = cx.global_mut::<Hosts>();
            hosts.work_under_way.insert(host.to_owned(), count);
            hosts.letting_go.remove(host);
            Hosts::connect(host, cx);
        }
    }

    /// A host no project names is let go of once the last of its work ends.
    pub(crate) fn end_work_on(host: &str, cx: &mut App) {
        if !cx.has_global::<Hosts>() {
            return;
        }
        let under_way = &mut cx.global_mut::<Hosts>().work_under_way;
        match under_way.get(host).copied() {
            Some(count) if count > 1 => {
                under_way.insert(host.to_owned(), count - 1);
            }
            _ => {
                under_way.remove(host);
            }
        }
        forget_unnamed_hosts_soon(cx);
    }

    /// The host's daemon once connected, `None` when this machine's did not
    /// start; when it `gives_up_on_failure`, `None` once a try to reach it fails.
    pub(crate) fn when_connected(
        host: Option<&str>,
        gives_up_on_failure: bool,
        cx: &mut App,
    ) -> Task<Option<Client>> {
        let Some(host) = host else {
            return Task::ready(Hosts::client(None, cx));
        };
        // Connects no host of its own: a pane outliving its project would
        // bring back one let go of.
        let Some(mut status) = Hosts::status_of(host, cx) else {
            return Task::ready(None);
        };
        cx.spawn(async move |_| {
            let mut has_tried = false;
            loop {
                match &*status.borrow_and_update() {
                    HostStatus::Connected(client) if !client.is_closed() => {
                        return Some(client.clone());
                    }
                    HostStatus::Unreachable(_) if has_tried && gives_up_on_failure => return None,
                    _ => {}
                }
                status.changed().await.ok()?;
                has_tried = true;
            }
        })
    }

    /// Keeps a connection to `host` from now on, if one is not kept already.
    pub(crate) fn connect(host: &str, cx: &mut App) {
        let Some(hosts) = cx.try_global::<Hosts>() else {
            return;
        };
        if hosts.remotes.contains_key(host) {
            return;
        }
        let remote = RemoteHost {
            destination: host.to_owned(),
            ssh: ssh_on_path().unwrap_or_else(|| PathBuf::from(SYSTEM_SSH)),
            builds: hosts.builds.clone(),
        };
        let link = {
            let _entered = hosts.runtime.enter();
            keep_connected(remote)
        };
        let status = link.status.clone();
        cx.global_mut::<Hosts>()
            .remotes
            .insert(host.to_owned(), link);
        follow_status(host.to_owned(), status, cx);
    }
}

fn connected_client(link: &HostLink) -> Option<Client> {
    match &*link.status.borrow() {
        HostStatus::Connected(client) if !client.is_closed() => Some(client.clone()),
        _ => None,
    }
}

/// A remote open that failed as its connection dropped is made again once
/// the host is back; the daemon hands back the pane's session if it was made.
pub(crate) fn is_opened_again_when_back(error: &ClientError, is_remote: bool) -> bool {
    is_remote && matches!(error, ClientError::Disconnected)
}

/// Hosts no project names and nothing else keeps.
fn unnamed_hosts(
    connected: impl IntoIterator<Item = HostName>,
    named: &BTreeSet<HostName>,
    kept: &BTreeSet<HostName>,
) -> Vec<HostName> {
    connected
        .into_iter()
        .filter(|host| !named.contains(host) && !kept.contains(host))
        .collect()
}

fn hosts_to_forget(cx: &App) -> Vec<HostName> {
    let Some(hosts) = cx.try_global::<Hosts>() else {
        return Vec::new();
    };
    let named = named_hosts(cx);
    // One that cannot be reached is not tried for ever for its closes: they wait in the state file.
    let is_out_of_reach =
        |host: &HostName| matches!(Hosts::state_of(host, cx), Some(HostState::Unreachable(_)));
    let mut kept = hosts_owed_closes(cx);
    kept.retain(|host| !is_out_of_reach(host));
    kept.extend(hosts.work_under_way.keys().cloned());
    unnamed_hosts(hosts.remotes.keys().cloned(), &named, &kept)
}

/// Dropping a host's link hangs up its ssh, so its daemon can reach its idle exit. It waits
/// for an answer still on its way to a helper there, and for a project that names the host.
fn forget_unnamed_hosts_soon(cx: &mut App) {
    let unnamed = hosts_to_forget(cx);
    let Some(hosts) = cx.try_global::<Hosts>() else {
        return;
    };
    let is_being_let_go = |host: &HostName| hosts.letting_go.contains_key(host);
    if unnamed.len() == hosts.letting_go.len() && unnamed.iter().all(is_being_let_go) {
        return;
    }
    let mut letting_go = std::mem::take(&mut cx.global_mut::<Hosts>().letting_go);
    letting_go.retain(|host, _| unnamed.contains(host));
    for host in unnamed {
        letting_go
            .entry(host.clone())
            .or_insert_with(|| let_go_after_a_wait(host, cx));
    }
    cx.global_mut::<Hosts>().letting_go = letting_go;
}

fn let_go_after_a_wait(host: HostName, cx: &App) -> Task<()> {
    let waiting = cx.background_executor().timer(FORGET_UNNAMED_AFTER);
    cx.spawn(async move |cx| {
        waiting.await;
        cx.update(|cx| {
            let is_unnamed = hosts_to_forget(cx).contains(&host);
            let hosts = cx.global_mut::<Hosts>();
            hosts.letting_go.remove(&host);
            if is_unnamed {
                hosts.remotes.remove(&host);
            }
        });
    })
}

/// Whether a worktree's files are here for this machine's own apps to open.
pub(crate) fn is_on_this_machine(worktree: &WorktreeId, cx: &App) -> bool {
    host_of_worktree(worktree, cx) == Some(Host::ThisMachine)
}

/// Where a tool asked about the project looks for it; `None` once it is off the list.
pub(crate) fn place_of_project(project: &ProjectId, cx: &App) -> Option<MachineFolder> {
    Some(MachineFolder {
        host: host_of_project(project, cx)?
            .remote_name()
            .map(str::to_owned),
        folder: project.to_path_buf(),
    })
}

/// Where a tool asked about the worktree looks for it; `None` once it is off the list.
pub(crate) fn place_of_worktree(worktree: &WorktreeId, cx: &App) -> Option<MachineFolder> {
    Some(MachineFolder {
        host: host_of_worktree(worktree, cx)?
            .remote_name()
            .map(str::to_owned),
        folder: worktree.to_path_buf(),
    })
}

/// `None` once the project is off the list.
pub(crate) fn host_of_project<'a>(project: &ProjectId, cx: &'a App) -> Option<Host<'a>> {
    let name = saved_workspace(cx)?.project(project)?.host.as_deref();
    Some(name.map_or(Host::ThisMachine, Host::Remote))
}

/// `None` once the worktree or its project is off the list.
pub(crate) fn host_of_worktree<'a>(worktree: &WorktreeId, cx: &'a App) -> Option<Host<'a>> {
    saved_workspace(cx)?.host_of(worktree)
}

/// Each host a project names is connected, and one none names is let go of soon.
/// The panes the change closed end their shells.
fn follow_named_hosts(cx: &mut App) {
    for host in named_hosts(cx) {
        Hosts::connect(&host, cx);
    }
    send_owed_closes(cx);
    forget_unnamed_hosts_soon(cx);
}

fn named_hosts(cx: &App) -> BTreeSet<HostName> {
    saved_workspace(cx)
        .map(|workspace| {
            workspace
                .projects
                .iter()
                .filter_map(|project| project.host.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Each connection made to the host is answered, watched and listed as this
/// machine's daemon is at launch.
fn follow_status(host: HostName, mut status: watch::Receiver<HostStatus>, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            let current = status.borrow_and_update().clone();
            if let HostStatus::Unreachable(reason) = &current {
                log_error(&format!("reaching {host}"), reason);
                cx.update(forget_unnamed_hosts_soon);
            }
            if let HostStatus::Connected(client) = current {
                cx.update(send_owed_closes);
                let requests = client.answer_window_requests().await;
                cx.update(|cx| match requests {
                    Ok(requests) => {
                        window_requests::answer_from(requests, client.clone(), Some(&host), cx);
                        agents::hear_worktree_states(&client, cx);
                        if let Some(services) = Hosts::services(cx) {
                            services.host_connected(Some(host.clone()), client.clone());
                        }
                        git_state::host_connected(&host, &client, cx);
                        agent_launch::find_agents(Some(&host), &client, cx);
                        settings::host_connected(&host, cx);
                        worktrees::refresh_host(&host, cx);
                        workspace::host_reconnected(&host, cx);
                    }
                    Err(error) => log_error("hearing a host's helper", &error),
                });
            }
            cx.update(|cx| cx.refresh_windows());
            if status.changed().await.is_err() {
                return;
            }
        }
    })
    .detach();
}

fn daemon_runtime() -> std::io::Result<Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("multishell-daemon")
        .enable_all()
        .build()
}

/// A second copy says only that it is one, as it starts no shell to miss the launch files.
fn tell_of_start_failures(
    socket: Option<SocketFailure>,
    launch_file: Option<LaunchFileFailure>,
    cx: &mut App,
) {
    let is_second_copy = socket
        .as_ref()
        .is_some_and(|failure| failure.kind == SocketFailureKind::InUse);
    if is_second_copy {
        yield_to_running_copy(cx);
    }
    if let Some(failure) = socket {
        alert(&alert_words::socket_not_served(&failure), cx);
    }
    if let Some(failure) = launch_file.filter(|_| !is_second_copy) {
        alert(&alert_words::launch_file_not_written(&failure), cx);
    }
}

/// The window opens with no terminals, so it says why.
pub(crate) fn tell_daemon_did_not_start(error: &HostsError, cx: &mut App) {
    log_error("starting this machine's terminal daemon", error);
    alert(&alert_words::terminal_not_started(&error.to_string()), cx);
}

/// This build's socket and shell files, in a state folder the socket's start makes if missing and
/// says it could not, and the helper beside the app, where one was built.
fn daemon_setup(paths: Option<StatePaths>) -> DaemonSetup {
    DaemonSetup {
        socket: paths.as_ref().map(StatePaths::socket_file),
        helper: own_helper(),
        integration_folder: paths.as_ref().map(StatePaths::shell_integration_directory),
        drops_directory: None,
        finds_tools_through_login_shell: true,
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use multishell_test_support::scratch::scratch_dir;

    use super::*;
    use crate::alerts::alerts_before_window_for_test;
    use crate::scratch_project::scratch_on_a_host;
    use crate::workspace_state::change;

    #[gpui::test]
    fn a_state_folder_that_cannot_be_made_says_session_reports_are_unavailable(
        cx: &mut TestAppContext,
    ) {
        let scratch = scratch_dir("state-folder");
        let in_the_way = scratch.path().join("in-the-way");
        std::fs::write(&in_the_way, "").unwrap();
        let folder = in_the_way.join("Multishell");
        let setup = DaemonSetup {
            helper: None,
            integration_folder: None,
            finds_tools_through_login_shell: false,
            ..daemon_setup(Some(StatePaths::new(folder.clone(), String::new())))
        };
        let runtime = daemon_runtime().unwrap();
        let daemon = runtime.block_on(start_in_process(setup)).unwrap();

        cx.update(|cx| {
            tell_of_start_failures(daemon.socket_failure, daemon.launch_file_failure, cx);
        });

        let alerts = cx.update(|cx| alerts_before_window_for_test(cx));
        let [alert] = alerts.as_slice() else {
            panic!("alerted {alerts:?}");
        };
        assert_eq!(alert.title, "Session state reports are unavailable");
        assert!(
            alert.message.contains(&folder.display().to_string()),
            "{}",
            alert.message
        );
    }

    #[gpui::test]
    fn a_launch_file_that_cannot_be_written_is_alerted_with_its_path_and_cause(
        cx: &mut TestAppContext,
    ) {
        let failure = LaunchFileFailure {
            path: "/state/bin/multishell".into(),
            error: std::io::ErrorKind::PermissionDenied.into(),
        };

        cx.update(|cx| tell_of_start_failures(None, Some(failure), cx));

        let alerts = cx.update(|cx| alerts_before_window_for_test(cx));
        let [alert] = alerts.as_slice() else {
            panic!("alerted {alerts:?}");
        };
        assert_eq!(alert.title, "Something went wrong");
        assert!(alert.message.starts_with("/state/bin/multishell\n\n"));
        assert!(alert.message.contains("permission denied"));
    }

    #[gpui::test]
    fn a_daemon_that_did_not_start_is_alerted_as_the_window_opens_no_terminals(
        cx: &mut TestAppContext,
    ) {
        let error = HostsError::Runtime(std::io::Error::other("no threads left"));

        cx.update(|cx| tell_daemon_did_not_start(&error, cx));

        let alerts = cx.update(|cx| alerts_before_window_for_test(cx));
        let [alert] = alerts.as_slice() else {
            panic!("alerted {alerts:?}");
        };
        assert_eq!(alert.title, "Something went wrong");
        assert!(
            alert.message.contains("no threads left"),
            "{}",
            alert.message
        );
    }

    #[test]
    fn only_a_remote_open_cut_off_by_its_connection_is_made_again() {
        let refused = ClientError::Refused(multishell_daemon::RequestFailure::LaunchFailed(
            "no such file".to_owned(),
        ));
        assert!(is_opened_again_when_back(&ClientError::Disconnected, true));
        assert!(!is_opened_again_when_back(
            &ClientError::Disconnected,
            false
        ));
        assert!(!is_opened_again_when_back(&refused, true));
    }

    #[gpui::test]
    fn a_host_whose_work_ended_or_beside_one_out_of_reach_is_kept_long_enough_to_answer(
        cx: &mut TestAppContext,
    ) {
        let (_working, working) = watch::channel(HostStatus::Connecting);
        let (other, other_status) = watch::channel(HostStatus::Connecting);
        cx.update(|cx| {
            Hosts::start_for_test(cx);
            Hosts::follow_for_test("working", working, cx);
            Hosts::follow_for_test("other", other_status, cx);
            Hosts::begin_work_on("working", cx);
            Hosts::begin_work_on("other", cx);
            Hosts::end_work_on("working", cx);
        });
        other.send_replace(HostStatus::Unreachable("refused".to_owned()));
        cx.run_until_parked();
        let is_kept = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            cx.read(|cx| Hosts::state_of("working", cx).is_some())
        };

        assert!(is_kept(cx));
        cx.executor().advance_clock(FORGET_UNNAMED_AFTER / 2);
        assert!(is_kept(cx));
        cx.update(|cx| {
            Hosts::begin_work_on("working", cx);
            Hosts::end_work_on("working", cx);
        });
        let past_the_first_wait = FORGET_UNNAMED_AFTER / 2 + Duration::from_millis(1);
        cx.executor().advance_clock(past_the_first_wait);
        assert!(is_kept(cx));
        cx.executor().advance_clock(FORGET_UNNAMED_AFTER);
        assert!(!is_kept(cx));
    }

    #[test]
    fn a_project_removed_from_a_host_has_no_daemon_and_never_this_machines() {
        let (scratch, _daemon) = scratch_on_a_host();
        let project = ProjectId::new(&scratch.repository);
        scratch.cx.update(|cx| {
            assert!(Hosts::of_project(&project, cx).is_some());

            change(cx, |store| store.remove_project(&project));

            assert!(Hosts::of_project(&project, cx).is_none());
        });
    }

    #[test]
    fn a_host_is_let_go_of_only_once_nothing_names_or_keeps_it() {
        let hosts = || ["named", "kept", "stray"].map(str::to_owned);
        let named = BTreeSet::from(["named".to_owned()]);
        let kept = BTreeSet::from(["kept".to_owned()]);

        assert_eq!(unnamed_hosts(hosts(), &named, &kept), ["stray"]);
    }
}
