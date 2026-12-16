//! The machines whose terminals this app shows: this one, whose daemon runs
//! inside the app, and each host a project names, whose daemon is reached
//! over ssh. See Docs/design/remote-hosts.md.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gpui::{App, Global, Task};
use multishell_core::model::project::HostName;
use multishell_daemon::helper_socket::SocketFailureKind;
use multishell_daemon::{
    BuildShelf, Client, ClientError, DaemonSetup, HostLink, HostStatus, HostsStandIn,
    InProcessDaemon, RemoteHost, ServiceStandIn, SessionId, StatePaths, keep_connected,
    ssh_on_path, start_in_process,
};
#[cfg(any(target_os = "linux", test))]
use tokio::runtime::Handle;
use tokio::runtime::Runtime;
use tokio::sync::watch;

use crate::app::log_error;
use crate::helper_hand_over::{own_folder_of_host_builds, own_helper};
use crate::workspace_state::{WorkspaceState, saved_workspace, yield_to_running_copy};
use crate::{
    agent_launch, agents, alert_words, editor_detection, git_state, settings, window_requests,
    workspace, worktrees,
};

/// Where no `ssh` is on the app's PATH, as a Mac app opened from the Finder
/// has only the system's.
const SYSTEM_SSH: &str = "/usr/bin/ssh";
/// A host no project names is let go of after this, time enough for a removed
/// project's panes to go and leave their closes.
const FORGET_UNNAMED_AFTER: Duration = Duration::from_secs(2);

/// The daemon's connection tasks run on this runtime; the client's futures
/// await only channels, so GPUI's executor polls them directly.
pub(crate) struct Hosts {
    runtime: Runtime,
    local: Client,
    remotes: HashMap<HostName, HostLink>,
    builds: BuildShelf,
    pane_end: PaneEnd,
    /// Adds under way on each host, which keep it though no project names it.
    adding: HashMap<HostName, usize>,
    stand_in: HostsStandIn,
}

/// What a pane's session needs of its host as the pane goes, taken when it
/// is made, as a pane goes with no `App` to ask.
#[derive(Clone, Default)]
pub(crate) struct PaneEnd {
    is_quitting: Arc<AtomicBool>,
    away_closes: AwayCloses,
}

/// Sessions of panes closed while their host was away, by host, to be closed
/// once it is back.
#[derive(Clone, Default)]
struct AwayCloses(Arc<Mutex<HashMap<HostName, Vec<SessionId>>>>);

/// How a closed pane's session ends.
#[derive(Debug, PartialEq, Eq)]
enum SessionClose {
    Now,
    WhenHostIsBack,
    /// A quit leaves a remote shell running, as its host's daemon does.
    Never,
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
    #[error("starting the async runtime: {0}")]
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
        } = runtime.block_on(start_in_process(daemon_setup()))?;
        if let Some(failure) = socket_failure {
            if failure.kind == SocketFailureKind::InUse {
                yield_to_running_copy(cx);
            }
            workspace::alert(&alert_words::socket_not_served(&failure), cx);
        }
        let requests = runtime.block_on(local.answer_window_requests())?;
        window_requests::answer_from(requests, local.clone(), None, cx);
        agents::hear_worktree_states(&local, cx);
        agent_launch::find_agents(None, &local, cx);
        editor_detection::find_editors(&local, cx);
        let pane_end = PaneEnd::default();
        let quitting = local.clone();
        let marks_quitting = pane_end.is_quitting.clone();
        cx.on_app_quit(move |_| {
            marks_quitting.store(true, Ordering::SeqCst);
            let shut_down = quitting.shut_down();
            async move {
                if let Err(error) = shut_down.await {
                    log_error("shutting down this machine's terminal daemon", &error);
                }
            }
        })
        .detach();
        cx.set_global(Hosts {
            runtime,
            local,
            remotes: HashMap::new(),
            builds: BuildShelf::new(own_helper(), own_folder_of_host_builds()),
            pane_end,
            adding: HashMap::new(),
            stand_in: HostsStandIn::default(),
        });
        follow_named_hosts(cx);
        cx.observe_global::<WorkspaceState>(follow_named_hosts)
            .detach();
        Ok(())
    }

    /// A daemon with no socket, so no test reaches the account's own.
    #[cfg(test)]
    pub(crate) fn start_for_test(cx: &mut App) {
        let runtime = daemon_runtime().unwrap();
        let local = runtime
            .block_on(start_in_process(DaemonSetup::default()))
            .unwrap()
            .client;
        cx.set_global(Hosts {
            runtime,
            local,
            remotes: HashMap::new(),
            builds: BuildShelf::new(None, None),
            pane_end: PaneEnd::default(),
            adding: HashMap::new(),
            stand_in: HostsStandIn::default(),
        });
    }

    /// For what needs a tokio runtime of its own accord, as a fetch over the network does.
    #[cfg(any(target_os = "linux", test))]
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

    /// `debug services stand-in` and `clear`, for this machine's daemon and every
    /// remote host's, as each runs its own tools. Ended once each has read what is
    /// in view again, or gone.
    pub(crate) fn stand_in_services(
        stand_in: Option<ServiceStandIn>,
        cx: &App,
    ) -> impl Future<Output = ()> + use<> {
        let sent = cx.try_global::<Hosts>().map(|hosts| {
            let remotes = || hosts.remotes.values().filter_map(connected_client);
            let connected = || {
                std::iter::once(hosts.local.clone())
                    .chain(remotes())
                    .collect()
            };
            hosts.stand_in.replace(stand_in, &connected)
        });
        async move {
            for answer in sent.into_iter().flatten() {
                if let Err(error) = answer.await {
                    log_error("changing what answers for a host's gh and circleci", &error);
                }
            }
        }
    }

    /// Every other machine connected now.
    pub(crate) fn connected_remotes(cx: &App) -> Vec<(HostName, Client)> {
        cx.try_global::<Hosts>()
            .into_iter()
            .flat_map(|hosts| hosts.remotes.keys())
            .filter_map(|host| Some((host.clone(), Hosts::client(Some(host), cx)?)))
            .collect()
    }

    pub(crate) fn are_services_stood_in_for(cx: &App) -> bool {
        cx.try_global::<Hosts>()
            .is_some_and(|hosts| hosts.stand_in.is_set())
    }

    /// The daemon of the host the project at `project` is on.
    pub(crate) fn of_project(project: &Path, cx: &App) -> Option<Client> {
        Hosts::client(host_of_project(project, cx).as_deref(), cx)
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

    /// For a pane to end its session with as it goes.
    pub(crate) fn pane_end(cx: &App) -> PaneEnd {
        cx.try_global::<Hosts>()
            .map(|hosts| hosts.pane_end.clone())
            .unwrap_or_default()
    }

    /// Connects `host` and keeps it while a project is added on it, before
    /// any project names it.
    pub(crate) fn begin_adding(host: &str, cx: &mut App) {
        if let Some(hosts) = cx.try_global::<Hosts>() {
            let count = hosts.adding.get(host).copied().unwrap_or(0) + 1;
            cx.global_mut::<Hosts>()
                .adding
                .insert(host.to_owned(), count);
            Hosts::connect(host, cx);
        }
    }

    /// The add is done, so a host it named for nothing is let go of.
    pub(crate) fn end_adding(host: &str, cx: &mut App) {
        if !cx.has_global::<Hosts>() {
            return;
        }
        let adding = &mut cx.global_mut::<Hosts>().adding;
        match adding.get(host).copied() {
            Some(count) if count > 1 => {
                adding.insert(host.to_owned(), count - 1);
            }
            _ => {
                adding.remove(host);
            }
        }
        forget_unnamed_hosts(cx);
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
            stand_in: hosts.stand_in.clone(),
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

impl PaneEnd {
    /// Hangs up a closed pane's session, now or once its host is back.
    pub(crate) fn close(&self, host: Option<&str>, client: &Client, session: SessionId) {
        let close = session_close(
            host.is_some(),
            self.is_quitting.load(Ordering::SeqCst),
            client.is_closed(),
        );
        match (close, host) {
            (SessionClose::Now, _) => drop(client.close_session(session)),
            (SessionClose::WhenHostIsBack, Some(host)) => self.away_closes.hold(host, session),
            (SessionClose::WhenHostIsBack | SessionClose::Never, _) => {}
        }
    }
}

/// A remote open that failed as its connection dropped is made again once
/// the host is back; the daemon hands back the pane's session if it was made.
pub(crate) fn is_opened_again_when_back(error: &ClientError, is_remote: bool) -> bool {
    is_remote && matches!(error, ClientError::Disconnected)
}

fn session_close(is_remote: bool, is_quitting: bool, is_away: bool) -> SessionClose {
    match (is_remote, is_quitting, is_away) {
        (true, true, _) => SessionClose::Never,
        (true, false, true) => SessionClose::WhenHostIsBack,
        _ => SessionClose::Now,
    }
}

impl AwayCloses {
    fn closes(&self) -> std::sync::MutexGuard<'_, HashMap<HostName, Vec<SessionId>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn hold(&self, host: &str, session: SessionId) {
        self.closes()
            .entry(host.to_owned())
            .or_default()
            .push(session);
    }

    fn take(&self, host: &str) -> Vec<SessionId> {
        self.closes().remove(host).unwrap_or_default()
    }

    fn hosts(&self) -> BTreeSet<HostName> {
        self.closes().keys().cloned().collect()
    }
}

/// Hosts no project names, no add is under way on and no close waits for.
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
    let mut kept = hosts.pane_end.away_closes.hosts();
    kept.extend(hosts.adding.keys().cloned());
    unnamed_hosts(hosts.remotes.keys().cloned(), &named, &kept)
}

/// Dropping a host's link hangs up its ssh, so its daemon can reach its idle exit.
fn forget_unnamed_hosts(cx: &mut App) {
    for host in hosts_to_forget(cx) {
        cx.global_mut::<Hosts>().remotes.remove(&host);
    }
}

fn forget_unnamed_hosts_soon(cx: &mut App) {
    if hosts_to_forget(cx).is_empty() {
        return;
    }
    let waiting = cx.background_executor().timer(FORGET_UNNAMED_AFTER);
    cx.spawn(async move |cx| {
        waiting.await;
        cx.update(forget_unnamed_hosts);
    })
    .detach();
}

/// Whether a worktree's files are here for this machine's own apps to open.
pub(crate) fn is_on_this_machine(worktree: &Path, cx: &App) -> bool {
    saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(worktree))
        .is_some_and(|it| host_of_project(&it.project_id, cx).is_none())
}

pub(crate) fn host_of_project(project: &Path, cx: &App) -> Option<HostName> {
    saved_workspace(cx)?.project(project)?.host.clone()
}

/// Each host a project names is connected, and one none names is let go of soon.
fn follow_named_hosts(cx: &mut App) {
    for host in named_hosts(cx) {
        Hosts::connect(&host, cx);
    }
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
            }
            if let HostStatus::Connected(client) = current {
                close_away_sessions(&host, &client, cx);
                let requests = client.answer_window_requests().await;
                cx.update(|cx| match requests {
                    Ok(requests) => {
                        window_requests::answer_from(requests, client.clone(), Some(&host), cx);
                        agents::hear_worktree_states(&client, cx);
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

/// Panes closed while the host was away end their sessions now, and the host
/// is let go of if they were all that kept it.
fn close_away_sessions(host: &str, client: &Client, cx: &mut gpui::AsyncApp) {
    cx.update(|cx| {
        let Some(hosts) = cx.try_global::<Hosts>() else {
            return;
        };
        let sessions = hosts.pane_end.away_closes.take(host);
        if sessions.is_empty() {
            return;
        }
        for session in sessions {
            drop(client.close_session(session));
        }
        forget_unnamed_hosts_soon(cx);
    });
}

fn daemon_runtime() -> std::io::Result<Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("multishell-daemon")
        .enable_all()
        .build()
}

/// This build's socket and shell files, in a state folder made if missing, and
/// the helper beside the app, where one was built.
fn daemon_setup() -> DaemonSetup {
    let paths = StatePaths::for_this_build().filter(|paths| {
        std::fs::create_dir_all(paths.directory())
            .inspect_err(|error| log_error("making the state folder", error))
            .is_ok()
    });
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
    use super::*;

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
    fn a_closed_pane_hangs_up_a_local_session_at_once_even_as_the_app_quits() {
        assert_eq!(session_close(false, false, false), SessionClose::Now);
        assert_eq!(session_close(false, true, false), SessionClose::Now);
    }

    #[test]
    fn a_remote_session_closed_while_its_host_is_away_waits_for_it_to_come_back() {
        assert_eq!(
            session_close(true, false, true),
            SessionClose::WhenHostIsBack
        );
        assert_eq!(session_close(true, false, false), SessionClose::Now);
    }

    #[test]
    fn a_quit_leaves_a_remote_session_running_whether_or_not_its_host_is_there() {
        assert_eq!(session_close(true, true, false), SessionClose::Never);
        assert_eq!(session_close(true, true, true), SessionClose::Never);
    }

    #[test]
    fn a_session_held_for_a_host_is_given_back_once_and_keeps_the_host_until_then() {
        let closes = AwayCloses::default();
        let session: SessionId = serde_json::from_str("7").unwrap();
        closes.hold("box", session);

        assert!(closes.hosts().contains("box"));
        assert_eq!(closes.take("box"), [session]);
        assert!(closes.take("box").is_empty());
        assert!(closes.hosts().is_empty());
    }

    #[test]
    fn a_host_is_let_go_of_only_once_nothing_names_or_keeps_it() {
        let hosts = || ["named", "kept", "stray"].map(str::to_owned);
        let named = BTreeSet::from(["named".to_owned()]);
        let kept = BTreeSet::from(["kept".to_owned()]);

        assert_eq!(unnamed_hosts(hosts(), &named, &kept), ["stray"]);
    }
}
