//! Real zsh, bash and fish in the in-process daemon with their integration,
//! reporting each typed command through this built helper to a stand-in app.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_daemon::control::{ReportedState, SessionStateReport};
use multishell_daemon::{
    Attachment, Client, DaemonSetup, SessionId, SessionLaunch, SessionUpdate, TerminalRules,
    TerminalSize, connect_in_process,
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

fn launch(shell: &str, home: &Path, pane: Uuid, socket: &Path) -> SessionLaunch {
    let home_text = home.display().to_string();
    SessionLaunch {
        pane,
        command: None,
        tab_command: None,
        action_script: None,
        shell: Some(PathBuf::from(shell)),
        directory: home.to_owned(),
        size: TerminalSize {
            columns: 100,
            rows: 30,
            cell_width: 8,
            cell_height: 16,
        },
        environment: vec![
            ("HOME".to_owned(), home_text.clone()),
            ("ZDOTDIR".to_owned(), home_text.clone()),
            ("XDG_CONFIG_HOME".to_owned(), format!("{home_text}/.config")),
            (
                "XDG_DATA_HOME".to_owned(),
                format!("{home_text}/.local/share"),
            ),
            ("HISTFILE".to_owned(), String::new()),
            ("BASH_ENV".to_owned(), String::new()),
            ("ENV".to_owned(), String::new()),
            ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
            ("PS1".to_owned(), "$ ".to_owned()),
            ("MULTISHELL_SOCKET".to_owned(), socket.display().to_string()),
            ("MULTISHELL_WORKTREE_PATH".to_owned(), "/w/repo".to_owned()),
        ],
        agent: None,
        colors: None,
        rules: TerminalRules::default(),
    }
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
        let pane = Uuid::new_v4();
        let session = client
            .open_session(launch(shell, home.path(), pane, app.path()))
            .await
            .unwrap();
        let attachment = client.attach(session).await.unwrap();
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

    fn type_line(&self, line: &str) {
        self.client
            .send_input(self.session, format!("{line}\r").into_bytes())
            .unwrap();
    }

    /// What the pane shows so far, for a failure's message.
    fn shown(&mut self) -> String {
        let mut shown = Vec::new();
        while let Ok(update) = self.attachment.updates.try_recv() {
            if let SessionUpdate::Snapshot(bytes) | SessionUpdate::Output(bytes) = update {
                shown.extend(bytes);
            }
        }
        String::from_utf8_lossy(&shown).escape_debug().to_string()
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

        tab.type_line("true");
        tab.type_line("false");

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
            assert_eq!(report.session, Some(tab.pane), "{shell}");
            assert_eq!(report.working_directory.as_deref(), Some("/w/repo"));
            assert_eq!(report.is_from_shell_integration, Some(true), "{shell}");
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
        tab.type_line("true");
    }

    tab.reports_once_there_are(6);
    assert_eq!(tab.helper_runs(), ["relay"]);
}
