//! The machines whose terminals this app shows: this one, whose daemon runs
//! inside the app, and each host a project names, whose daemon is reached
//! over ssh. See Docs/design/remote-hosts.md.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{App, Global, Task};
use multishell_core::model::project::HostName;
use multishell_daemon::{
    BuildShelf, Client, ClientError, DaemonSetup, HostStatus, RemoteHost, StatePaths,
    connect_in_process, keep_connected, ssh_on_path,
};
use tokio::runtime::Runtime;
use tokio::sync::watch;

use crate::app::log_error;
use crate::workspace_state::saved_workspace;
use crate::{agent_launch, agents, git_state, window_requests, workspace, worktrees};

/// The helper Cargo builds beside the app; see multishell-cli's Cargo.toml.
const HELPER_FILE_NAME: &str = "multishell-cli";
/// Where no `ssh` is on the app's PATH, as a Mac app opened from the Finder
/// has only the system's.
const SYSTEM_SSH: &str = "/usr/bin/ssh";

/// The daemon's connection tasks run on this runtime; the client's futures
/// await only channels, so GPUI's executor polls them directly.
pub(crate) struct Hosts {
    runtime: Runtime,
    local: Client,
    remotes: HashMap<HostName, watch::Receiver<HostStatus>>,
    builds: BuildShelf,
    is_quitting: Arc<AtomicBool>,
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
    /// The local daemon serves the helper's socket and hands the window its
    /// requests; quitting stops both and removes the shell integration's files.
    /// A host's daemon is left running, its shells with it.
    pub(crate) fn start(cx: &mut App) -> Result<(), HostsError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("multishell-daemon")
            .enable_all()
            .build()?;
        let local = runtime.block_on(connect_in_process(daemon_setup()))?;
        let requests = runtime.block_on(local.answer_window_requests())?;
        window_requests::answer_from(requests, local.clone(), None, cx);
        agents::hear_worktree_states(&local, cx);
        agent_launch::find_agents(None, &local, cx);
        let is_quitting = Arc::new(AtomicBool::new(false));
        let quitting = local.clone();
        let marks_quitting = is_quitting.clone();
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
        let app_folder = std::env::current_exe()
            .ok()
            .and_then(|app| Some(app.parent()?.to_path_buf()));
        cx.set_global(Hosts {
            runtime,
            local,
            remotes: HashMap::new(),
            builds: BuildShelf::new(
                helper_beside_the_app(),
                app_folder.filter(|folder| folder.is_dir()),
            ),
            is_quitting,
        });
        connect_saved_hosts(cx);
        Ok(())
    }

    /// `None` for this machine when its daemon did not start, which `start`
    /// reported, and for a host not connected now.
    pub(crate) fn client(host: Option<&str>, cx: &App) -> Option<Client> {
        let hosts = cx.try_global::<Hosts>()?;
        let Some(host) = host else {
            return Some(hosts.local.clone());
        };
        match &*hosts.remotes.get(host)?.borrow() {
            HostStatus::Connected(client) if !client.is_closed() => Some(client.clone()),
            _ => None,
        }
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
        Some(cx.try_global::<Hosts>()?.remotes.get(host)?.clone())
    }

    /// Set as the app quits, before its panes go, so a remote pane leaves
    /// its shell running on the host.
    pub(crate) fn quitting_flag(cx: &App) -> Arc<AtomicBool> {
        cx.try_global::<Hosts>()
            .map(|hosts| hosts.is_quitting.clone())
            .unwrap_or_default()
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
        Hosts::connect(host, cx);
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
        let status = {
            let _entered = hosts.runtime.enter();
            keep_connected(remote)
        };
        cx.global_mut::<Hosts>()
            .remotes
            .insert(host.to_owned(), status.clone());
        follow_status(host.to_owned(), status, cx);
    }
}

pub(crate) fn host_of_project(project: &Path, cx: &App) -> Option<HostName> {
    saved_workspace(cx)?.project(project)?.host.clone()
}

fn connect_saved_hosts(cx: &mut App) {
    let hosts: Vec<HostName> = saved_workspace(cx)
        .map(|workspace| {
            workspace
                .projects
                .iter()
                .filter_map(|project| project.host.clone())
                .collect()
        })
        .unwrap_or_default();
    for host in hosts {
        Hosts::connect(&host, cx);
    }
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
                let requests = client.answer_window_requests().await;
                cx.update(|cx| match requests {
                    Ok(requests) => {
                        window_requests::answer_from(requests, client.clone(), Some(&host), cx);
                        agents::hear_worktree_states(&client, cx);
                        git_state::host_connected(&host, &client, cx);
                        agent_launch::find_agents(Some(&host), &client, cx);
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

/// This build's socket, in a state folder made if missing, and the helper
/// beside the app, where one was built.
fn daemon_setup() -> DaemonSetup {
    let socket = StatePaths::for_this_build().and_then(|paths| {
        std::fs::create_dir_all(paths.directory())
            .inspect_err(|error| log_error("making the state folder", error))
            .ok()?;
        Some(paths.socket_file())
    });
    DaemonSetup {
        socket,
        helper: helper_beside_the_app(),
        integration_folder: None,
    }
}

fn helper_beside_the_app() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .map(|app| app.with_file_name(HELPER_FILE_NAME))
        .filter(|helper| helper.is_file())
}
