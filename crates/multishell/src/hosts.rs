//! The machines whose terminals this app shows: this one, whose daemon runs inside the app, and
//! each host a project names, whose daemon is reached over ssh. See docs/design/remote-hosts.md.

mod closed_panes;
#[cfg(test)]
mod closed_panes_tests;
mod letting_go;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use gpui::{App, AsyncApp, Global, Task};
use multishell_core::model::project::{Host, HostName, ProjectId};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::system_words::system_words;
use multishell_daemon::helper_socket::{SocketFailure, SocketFailureKind};
use multishell_daemon::{
    BuildShelf, Client, ClientError, DaemonSetup, HostLink, HostStatus, InProcessDaemon,
    LaunchFileFailure, RemoteHost, StatePaths, keep_connected, ssh_on_path, start_in_process,
};
use multishell_services::MachineFolder;
use tokio::runtime::{Handle, Runtime};
use tokio::sync::watch;

use crate::app::log_error;
use crate::dialogs::alert_words;
use crate::dialogs::alerts::alert;
use crate::helper_hand_over::{own_folder_of_host_builds, own_helper};
use crate::workspace_state::{
    WorkspaceState, listed_project, listed_worktree, saved_workspace, yield_to_running_copy,
};
use crate::{
    agent_launch, agents, editor_detection, git_state, services, settings, window_requests,
    workspace, worktrees,
};
pub(crate) use closed_panes::owe_close;
use closed_panes::{hosts_owed_closes, send_owed_closes};
#[cfg(test)]
pub(crate) use letting_go::LET_GO_AFTER;
use letting_go::let_go_of_unnamed_hosts_soon;

/// Where no `ssh` is on the app's PATH, as a Mac app opened from the Finder
/// has only the system's.
const SYSTEM_SSH: &str = "/usr/bin/ssh";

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

/// What a wait for a host does once a try to reach it fails.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WhenUnreachable {
    KeepWaiting,
    GiveUp,
}

impl Hosts {
    fn new(runtime: Runtime, local: Client, builds: BuildShelf) -> Hosts {
        Hosts {
            runtime,
            local,
            remotes: HashMap::new(),
            builds,
            closing: HashSet::new(),
            work_under_way: HashMap::new(),
            letting_go: HashMap::new(),
        }
    }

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
        services::start(runtime.handle().clone(), local.clone(), cx);
        let builds = BuildShelf::new(own_helper(), own_folder_of_host_builds());
        cx.set_global(Hosts::new(runtime, local, builds));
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
        // The daemon's and the services' own threads wake what hears them.
        cx.background_executor().allow_parking();
        let runtime = daemon_runtime().unwrap();
        let local = runtime
            .block_on(start_in_process(DaemonSetup::default()))
            .unwrap()
            .client;
        services::start_for_test(runtime.handle().clone(), local.clone(), cx);
        cx.set_global(Hosts::new(runtime, local, BuildShelf::new(None, None)));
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
        client_of_link(hosts.remotes.get(host)?)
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

    /// The daemon of the host the project at `project` is on; `None` once it is off the list.
    pub(crate) fn of_project(project: &ProjectId, cx: &App) -> Option<Client> {
        Hosts::client(host_of_project(project, cx)?.remote_name(), cx)
    }

    /// The daemon of the host the worktree is on; `None` once it is off the list.
    pub(crate) fn of_worktree(worktree: &WorktreeId, cx: &App) -> Option<Client> {
        Hosts::of_project(&listed_worktree(worktree, cx)?.project_id, cx)
    }

    /// An add reads it before letting go of a host no project names.
    pub(crate) fn unreachable_reason(host: Option<&str>, cx: &App) -> Option<String> {
        match Hosts::state_of(host?, cx)? {
            HostState::Unreachable(reason) => Some(reason),
            _ => None,
        }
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

    /// The host's daemon once connected, `None` when this machine's did not
    /// start, or once a try to reach the host fails and the caller gives up.
    pub(crate) fn when_connected(
        host: Option<&str>,
        when_unreachable: WhenUnreachable,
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
                    HostStatus::Unreachable(_)
                        if has_tried && when_unreachable == WhenUnreachable::GiveUp =>
                    {
                        return None;
                    }
                    _ => {}
                }
                status.changed().await.ok()?;
                has_tried = true;
            }
        })
    }

    /// Keeps a connection to `host` from now on, if one is not kept already.
    fn connect(host: &str, cx: &mut App) {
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

fn client_of_link(link: &HostLink) -> Option<Client> {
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

/// Whether a worktree's files are here for this machine's own apps to open.
pub(crate) fn is_on_this_machine(worktree: &WorktreeId, cx: &App) -> bool {
    host_of_worktree(worktree, cx) == Some(Host::ThisMachine)
}

/// Where a tool asked about the project looks for it; `None` once it is off the list.
pub(crate) fn place_of_project(project: &ProjectId, cx: &App) -> Option<MachineFolder> {
    Some(MachineFolder {
        host: host_of_project(project, cx)?.to_host_name(),
        folder: project.to_path_buf(),
    })
}

/// Where a tool asked about the worktree looks for it; `None` once it is off the list.
pub(crate) fn place_of_worktree(worktree: &WorktreeId, cx: &App) -> Option<MachineFolder> {
    Some(MachineFolder {
        host: host_of_worktree(worktree, cx)?.to_host_name(),
        folder: worktree.to_path_buf(),
    })
}

/// `None` once the project is off the list.
pub(crate) fn host_of_project<'a>(project: &ProjectId, cx: &'a App) -> Option<Host<'a>> {
    let name = listed_project(project, cx)?.host.as_deref();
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
    let_go_of_unnamed_hosts_soon(cx);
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
                cx.update(let_go_of_unnamed_hosts_soon);
            }
            if let HostStatus::Connected(client) = current {
                cx.update(send_owed_closes);
                let requests = client.answer_window_requests().await;
                cx.update(|cx| match requests {
                    Ok(requests) => {
                        window_requests::answer_from(requests, client.clone(), Some(&host), cx);
                        agents::hear_worktree_states(&client, cx);
                        if let Some(services) = services::connection(cx) {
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
        build_folder: None,
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use multishell_test_support::scratch::scratch_dir;

    use super::*;
    use crate::dialogs::alerts::alerts_before_window_for_test;
    use crate::test_support::scratch_project::scratch_on_a_host;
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
}
