//! Real zsh, bash and fish in the in-process daemon with their integration,
//! reporting each typed command through this built helper to a stand-in app.
#![allow(
    clippy::expect_used,
    clippy::let_underscore_must_use,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_daemon::control::{ReportedState, SessionStateReport};
use multishell_daemon::test_support::{launch_in, open_and_attach, type_line};
use multishell_daemon::{
    Attachment, Client, DaemonSetup, SessionId, SessionLaunch, connect_in_process,
};
use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::shells;
use multishell_test_support::wait::poll_until;
use support::Listener;
use tempfile::TempDir;
use uuid::Uuid;

const PATIENCE: Duration = Duration::from_secs(15);

/// The built helper behind a script that writes down each command it is run
/// for, so a test can tell a relayed report from one a helper each.
fn counting_helper(home: &Path) -> (PathBuf, PathBuf) {
    let log = home.join("helper-runs.log");
    let helper = write_script(
        &format!(
            "echo \"$1\" >> '{}'\nexec '{}' \"$@\"\n",
            log.display(),
            env!("CARGO_BIN_EXE_multishell-cli")
        ),
        &home.join("multishell"),
    )
    .unwrap();
    (helper, log)
}

fn launch(shell: &str, home: &Path, socket: &Path) -> SessionLaunch {
    let mut launch = SessionLaunch {
        shell: Some(PathBuf::from(shell)),
        ..launch_in(home)
    };
    launch.environment.extend([
        ("PS1".to_owned(), "$ ".to_owned()),
        ("MULTISHELL_SOCKET".to_owned(), socket.display().to_string()),
        ("MULTISHELL_WORKTREE_PATH".to_owned(), "/w/repo".to_owned()),
    ]);
    launch
}

struct ShellTab {
    client: Client,
    attachment: Attachment,
    session: SessionId,
    home: TempDir,
    helper_log: PathBuf,
    pane: Uuid,
    app: Listener,
}

impl ShellTab {
    async fn start(shell: &str) -> ShellTab {
        let home = scratch_dir("through-helper");
        let (helper, helper_log) = counting_helper(home.path());
        let setup = DaemonSetup {
            helper: Some(helper),
            ..DaemonSetup::default()
        };
        let client = connect_in_process(setup).await.unwrap();
        let app = Listener::new(None);
        let launch = launch(shell, home.path(), app.path());
        let pane = launch.pane;
        let (session, attachment) = open_and_attach(&client, launch).await;
        ShellTab {
            client,
            attachment,
            session,
            home,
            helper_log,
            pane,
            app,
        }
    }

    /// What the pane shows so far, for a failure's message.
    fn shown(&mut self) -> String {
        let mut shown = String::new();
        while let Ok(update) = self.attachment.updates.try_recv() {
            shown.extend(update.text_for_tests());
        }
        shown.escape_debug().to_string()
    }

    fn reports_once_there_are(&mut self, count: usize) -> Vec<SessionStateReport> {
        let parsed = || -> Vec<SessionStateReport> {
            self.app
                .lines()
                .iter()
                .filter_map(|line| SessionStateReport::parse(line))
                .collect()
        };
        if !poll_until(PATIENCE, || parsed().len() >= count) {
            panic!("{:?} after {}", self.app.lines(), self.shown());
        }
        parsed()
    }

    fn helper_runs(&self) -> Vec<String> {
        std::fs::read_to_string(&self.helper_log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn shells_with_hooks() -> Vec<&'static str> {
    let mut found = shells::installed(&["/bin/zsh", "/usr/bin/zsh", "/bin/bash"]);
    found.extend(shells::fish());
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn each_shell_reports_a_command_starting_and_how_it_ended_for_its_own_pane() {
    for shell in shells_with_hooks() {
        let mut tab = ShellTab::start(shell).await;

        type_line(&tab.client, tab.session, "true");
        type_line(&tab.client, tab.session, "false");

        let reports = tab.reports_once_there_are(4);
        let states: Vec<ReportedState> = reports.iter().map(|report| report.state).collect();
        assert_eq!(
            states,
            [
                ReportedState::Running,
                ReportedState::Done,
                ReportedState::Running,
                ReportedState::Error
            ],
            "{shell}"
        );
        for report in &reports {
            assert_eq!(report.pane, Some(tab.pane), "{shell}");
            assert_eq!(report.working_directory.as_deref(), Some("/w/repo"));
            assert!(report.is_from_shell_integration, "{shell}");
        }
        assert!(reports[1].duration.is_some_and(|seconds| seconds >= 0.0));
        drop(tab.home);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn bash_reports_every_command_through_one_relay_rather_than_a_helper_each() {
    if !shells::is_installed("/bin/bash") {
        return;
    }
    let mut tab = ShellTab::start("/bin/bash").await;

    for _ in 0..3 {
        type_line(&tab.client, tab.session, "true");
    }

    tab.reports_once_there_are(6);
    assert_eq!(tab.helper_runs(), ["relay"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn bash_still_sends_the_line_it_wrote_as_it_exits_while_a_child_holds_the_pipe() {
    if !shells::is_installed("/bin/bash") {
        return;
    }
    let mut tab = ShellTab::start("/bin/bash").await;

    let until_the_home_goes = r#"while [ -d "$HOME" ]; do sleep 0.1; done"#;
    type_line(
        &tab.client,
        tab.session,
        &format!("sh -c '{until_the_home_goes}' </dev/null >/dev/null 2>&1 &"),
    );
    tab.reports_once_there_are(2);
    type_line(&tab.client, tab.session, "exit");

    let reports = tab.reports_once_there_are(3);
    let states: Vec<ReportedState> = reports.iter().map(|report| report.state).collect();
    assert_eq!(
        states,
        [
            ReportedState::Running,
            ReportedState::Done,
            ReportedState::Running
        ]
    );
}
