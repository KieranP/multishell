//! What the suites of this crate and those above ask of a daemon with no host to run it on, and
//! the sessions they open on it.
// Test code alone turns this module on, so a daemon that will not start fails the test.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use multishell_core::shared::terminal::{TerminalRules, TerminalSize};
use multishell_test_support::scratch::ScratchSocket;
use multishell_test_support::shells::scratch_home_environment;
use tokio::io::{copy_bidirectional, duplex};
use tokio::sync::{Notify, mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use uuid::Uuid;

use crate::client::{Client, SessionUpdate};
use crate::connection::{AppPlace, connect_in_process, serve};
use crate::control::SessionStateReport;
use crate::daemon::{Daemon, DaemonSetup};
use crate::git_watch::{GitStateEvent, GitWatchHandle, GitWatchOrder};
use crate::helper_socket::send;
use crate::login_environment::LoginEnvironment;
use crate::protocol::{Event, Frame, LaunchCommand, SessionLaunch, SessionProgram};
use crate::repository_facts::{RepositoryFacts, RepositoryQuestion};

const LINK_BUFFER: usize = 4096;
const EVENTS_QUEUED: usize = 64;
/// For a loaded machine; what a test waits for comes far sooner.
const PATIENCE: Duration = Duration::from_secs(20);

/// `/bin/sh` at a prompt in `home`, which it reads its startup files from and never the account's:
/// a test's launch is this with the fields it is about changed.
pub fn launch_in(home: &Path) -> SessionLaunch {
    let mut environment = scratch_home_environment(home);
    environment.push(("PATH".to_owned(), "/usr/bin:/bin".to_owned()));
    SessionLaunch {
        pane: Uuid::new_v4(),
        runs: SessionProgram::Shell,
        shell: Some("/bin/sh".into()),
        directory: home.to_path_buf(),
        size: TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        },
        environment,
        agent: None,
        colors: None,
        rules: TerminalRules::default(),
    }
}

/// `launch_in` running `script` in place of a prompt.
pub fn shell_script_in(home: &Path, script: &str) -> SessionLaunch {
    let command = LaunchCommand {
        program: "/bin/sh".into(),
        arguments: vec!["-c".to_owned(), script.to_owned()],
    };
    SessionLaunch {
        runs: SessionProgram::Command(command),
        ..launch_in(home)
    }
}

/// A session's text up to `wanted`. What a program wrote before the attach is in the snapshot.
pub async fn output_until(updates: &mut mpsc::Receiver<SessionUpdate>, wanted: &str) -> String {
    let mut text = String::new();
    let gathering = async {
        while !text.contains(wanted) {
            let Some(update) = updates.recv().await else {
                return false;
            };
            text.extend(update.text_for_tests());
        }
        true
    };
    let has_come = timeout(PATIENCE, gathering).await == Ok(true);
    assert!(has_come, "{wanted:?} never came, only {text:?}");
    text
}

/// A client of a daemon in this process that hears its panes' helpers on `socket`.
pub async fn serving(socket: &ScratchSocket) -> Client {
    let setup = DaemonSetup {
        socket: Some(socket.path().to_owned()),
        ..DaemonSetup::default()
    };
    connect_in_process(setup).await.unwrap()
}

/// Sends `report` as a pane's helper does.
pub async fn report(socket: &Path, report: SessionStateReport) {
    let line = report.encoded_line().unwrap();
    let socket = socket.to_owned();
    let sending = move || send(&line, &socket, Some(PATIENCE));
    tokio::task::spawn_blocking(sending).await.unwrap().unwrap();
}

/// A daemon in this process at the far end of a link that can be cut, as a
/// host's ssh dies.
pub struct LinkedDaemon {
    pub client: Client,
    daemon: Daemon,
    link: JoinHandle<()>,
    stalled: Arc<Notify>,
    has_stalled: Arc<Notify>,
}

impl LinkedDaemon {
    pub async fn connect() -> LinkedDaemon {
        let (daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        LinkedDaemon::linked_to(daemon).await
    }

    /// To the same daemon, as once its host is back.
    pub async fn connect_again(&self) -> LinkedDaemon {
        LinkedDaemon::linked_to(self.daemon.clone()).await
    }

    async fn linked_to(daemon: Daemon) -> LinkedDaemon {
        let (app_end, mut near) = duplex(LINK_BUFFER);
        let (mut far, daemon_end) = duplex(LINK_BUFFER);
        tokio::spawn(serve(daemon_end, daemon.clone(), AppPlace::ThisProcess));
        let stalled = Arc::new(Notify::new());
        let has_stalled = Arc::new(Notify::new());
        let (stalling, noting) = (stalled.clone(), has_stalled.clone());
        let link = tokio::spawn(async move {
            tokio::select! {
                _either_end_hung_up = copy_bidirectional(&mut near, &mut far) => {}
                () = stalling.notified() => {
                    noting.notify_one();
                    std::future::pending().await
                }
            }
        });
        LinkedDaemon {
            client: Client::connect(app_end).await.unwrap(),
            daemon,
            link,
            stalled,
            has_stalled,
        }
    }

    /// Carries nothing from now on with neither end told, as a network gone
    /// before ssh notices.
    pub async fn stall_link(&self) {
        self.stalled.notify_one();
        self.has_stalled.notified().await;
    }

    /// Returns once the client has heard of it.
    pub async fn cut_link(&self) {
        self.link.abort();
        self.client.closed().await;
    }

    pub fn has_running_program(&self) -> bool {
        self.daemon.sessions.has_running_program()
    }
}

/// A connection's git watch without the connection, run with a git of the test's.
pub struct LoneGitWatch(GitWatchHandle);

impl LoneGitWatch {
    pub fn with_git(git: PathBuf) -> (LoneGitWatch, mpsc::Receiver<GitStateEvent>) {
        let (sender, mut frames) = mpsc::channel(EVENTS_QUEUED);
        let (events, received) = mpsc::channel(EVENTS_QUEUED);
        tokio::spawn(async move {
            while let Some(frame) = frames.recv().await {
                if let Frame::Event(Event::GitState(event)) = frame
                    && events.send(event).await.is_err()
                {
                    return;
                }
            }
        });
        let watch = LoneGitWatch(GitWatchHandle::start_with_git(git, sender));
        (watch, received)
    }

    pub fn order(&self, order: GitWatchOrder) {
        self.0.order(order);
    }

    /// Answered once the events of a scan begun after this call are sent.
    pub fn read_branches(&self, project: PathBuf) -> oneshot::Receiver<()> {
        self.0.read_branches(project)
    }

    pub fn note_fetch(&self, project: PathBuf) {
        self.0.fetch_noter(project)();
    }
}

/// What a host's daemon would answer, with a git of the test's and an `ssh`
/// from the PATH of `environment`.
pub async fn repository_facts(
    question: &RepositoryQuestion,
    git: &Path,
    environment: Arc<LoginEnvironment>,
) -> Option<RepositoryFacts> {
    RepositoryFacts::answering(question, git, async { environment }).await
}
