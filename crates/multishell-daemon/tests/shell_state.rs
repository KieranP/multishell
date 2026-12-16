//! A real zsh, bash and fish started with their integration through the
//! in-process daemon: what each reports of its title, directory and state.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use multishell_daemon::{
    Attachment, Client, DaemonSetup, SessionId, SessionLaunch, SessionState, SessionSummary,
    SessionUpdate, TerminalRules, TerminalSize, connect_in_process,
};
use multishell_test_support::scratch::{physical_path, scratch_dir};
use multishell_test_support::shells;
use tempfile::TempDir;
use tokio::time::timeout;

const PATIENCE: Duration = Duration::from_secs(15);
/// fish 4 writes its own marks; an earlier one writes none.
const FIRST_FISH_WITH_MARKS: u32 = 4;

struct ShellSession {
    client: Client,
    session: SessionId,
    attachment: Attachment,
    summary: SessionSummary,
    shown: Vec<u8>,
    home: TempDir,
}

/// Every place a shell reads or writes a startup or history file is the
/// scratch home's.
fn launch(shell: &Path, home: &Path) -> SessionLaunch {
    let home_text = home.display().to_string();
    SessionLaunch {
        pane: uuid::Uuid::new_v4(),
        command: None,
        tab_command: None,
        action_script: None,
        shell: Some(shell.to_owned()),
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
            ("GHOSTTY_SHELL_FEATURES".to_owned(), "title".to_owned()),
        ],
        agent: None,
        colors: None,
        rules: TerminalRules::default(),
    }
}

impl ShellSession {
    async fn start(shell: &Path) -> ShellSession {
        let home = scratch_dir("shell-state");
        let client = connect_in_process(DaemonSetup::default()).await.unwrap();
        let session = client
            .open_session(launch(shell, home.path()))
            .await
            .unwrap();
        let attachment = client.attach(session).await.unwrap();
        ShellSession {
            client,
            session,
            attachment,
            summary: SessionSummary::default(),
            shown: Vec::new(),
            home,
        }
    }

    fn type_line(&self, line: &str) {
        self.client
            .send_input(self.session, format!("{line}\r").into_bytes())
            .unwrap();
    }

    async fn set_seen(&self, is_seen: bool) {
        self.client.set_seen(self.session, is_seen).await.unwrap();
    }

    /// The summaries the session sends, until one passes `wanted`.
    async fn wait_for(&mut self, what: &str, wanted: impl Fn(&SessionSummary) -> bool) {
        let waited = timeout(PATIENCE, async {
            while !wanted(&self.summary) {
                match self.attachment.updates.recv().await {
                    Some(SessionUpdate::Changed(summary)) => self.summary = summary,
                    Some(
                        SessionUpdate::News(_)
                        | SessionUpdate::AgentDirectoryMoved(_)
                        | SessionUpdate::ClipboardRequested(_)
                        | SessionUpdate::PasswordPrompt(_),
                    ) => {}
                    Some(SessionUpdate::Exited(exit)) => {
                        panic!("the shell exited {exit:?}: {}", self.shown_text());
                    }
                    Some(SessionUpdate::Snapshot(bytes) | SessionUpdate::Output(bytes)) => {
                        self.shown.extend(bytes);
                    }
                    None => panic!("the session's updates ended"),
                }
            }
        })
        .await;
        assert!(
            waited.is_ok(),
            "never {what}; last {:?} after {}",
            self.summary,
            self.shown_text()
        );
    }

    /// The summary as the daemon holds it once every request sent before has
    /// landed: a fresh attach sends it right after the snapshot. Updates still
    /// in flight from the first attach arrive ahead of that snapshot.
    async fn summary_now(&mut self) -> SessionSummary {
        self.attachment = self.client.attach(self.session).await.unwrap();
        let received = timeout(PATIENCE, async {
            loop {
                match self.attachment.updates.recv().await {
                    Some(SessionUpdate::Snapshot(_)) => break,
                    Some(_) => {}
                    None => panic!("the session's updates ended"),
                }
            }
            match self.attachment.updates.recv().await {
                Some(SessionUpdate::Changed(summary)) => summary,
                other => panic!("an attach sent {other:?} after its snapshot"),
            }
        })
        .await;
        received.expect("an attach sent no summary")
    }

    fn shown_text(&self) -> String {
        String::from_utf8_lossy(&self.shown)
            .escape_debug()
            .to_string()
    }

    async fn wait_for_prompt(&mut self) {
        let home = physical_path(self.home.path()).unwrap();
        self.wait_for("reported its directory", |summary| {
            summary.directory.as_deref().and_then(physical_path) == Some(home.clone())
        })
        .await;
    }

    async fn wait_for_state(&mut self, state: Option<SessionState>) {
        self.wait_for(&format!("reached {state:?}"), |summary| {
            summary.state == state
        })
        .await;
    }
}

fn integrated_shells() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = shells::installed(&["/bin/zsh", "/bin/bash"])
        .into_iter()
        .map(PathBuf::from)
        .collect();
    found.extend(
        shells::fish()
            .filter(|fish| fish_major_version(fish) >= Some(FIRST_FISH_WITH_MARKS))
            .map(PathBuf::from),
    );
    found
}

fn fish_major_version(fish: &str) -> Option<u32> {
    let output = Command::new(fish).arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.rsplit(' ')
        .next()?
        .split('.')
        .next()?
        .trim()
        .parse()
        .ok()
}

#[tokio::test]
async fn a_failing_command_leaves_a_failed_dot_that_being_looked_at_keeps() {
    for shell in integrated_shells() {
        let mut session = ShellSession::start(&shell).await;
        session.wait_for_prompt().await;
        session.set_seen(true).await;
        session.wait_for_state(None).await;
        session.type_line("false");
        session.wait_for_state(Some(SessionState::Failed)).await;
        session.set_seen(false).await;
        session.set_seen(true).await;
        assert_eq!(
            session.summary_now().await.state,
            Some(SessionState::Failed),
            "{shell:?}"
        );
    }
}

#[tokio::test]
async fn a_command_works_then_ends_done_where_nobody_looks_and_looking_clears_it() {
    for shell in integrated_shells() {
        let mut session = ShellSession::start(&shell).await;
        session.wait_for_prompt().await;
        session.set_seen(true).await;
        session.wait_for_state(None).await;
        session.set_seen(false).await;
        session.type_line("sleep 1");
        session.wait_for_state(Some(SessionState::Running)).await;
        session.wait_for_state(Some(SessionState::Done)).await;
        session.set_seen(true).await;
        session.wait_for_state(None).await;
    }
}

#[tokio::test]
async fn a_command_that_ends_in_a_pane_being_looked_at_leaves_no_dot() {
    for shell in integrated_shells() {
        let mut session = ShellSession::start(&shell).await;
        session.wait_for_prompt().await;
        session.set_seen(true).await;
        session.type_line("sleep 1");
        session.wait_for_state(Some(SessionState::Running)).await;
        session.wait_for_state(None).await;
    }
}

#[tokio::test]
async fn the_shell_titles_its_tab_by_its_directory_and_reports_a_cd() {
    for shell in integrated_shells() {
        let mut session = ShellSession::start(&shell).await;
        session.wait_for_prompt().await;
        session
            .wait_for("titled itself", |summary| summary.title.is_some())
            .await;
        let folder = session.home.path().join("deeper");
        std::fs::create_dir(&folder).unwrap();
        session.type_line("cd deeper");
        let deeper = physical_path(&folder).unwrap();
        session
            .wait_for("reported the cd", |summary| {
                summary.directory.as_deref().and_then(physical_path) == Some(deeper.clone())
            })
            .await;
        session
            .wait_for("titled itself by the new directory", |summary| {
                summary
                    .title
                    .as_deref()
                    .is_some_and(|title| title.ends_with("deeper"))
            })
            .await;
    }
}

#[tokio::test]
async fn the_users_clear_takes_a_failed_dot_away() {
    for shell in integrated_shells() {
        let mut session = ShellSession::start(&shell).await;
        session.wait_for_prompt().await;
        session.type_line("false");
        session.wait_for_state(Some(SessionState::Failed)).await;
        session.client.clear_state(session.session).await.unwrap();
        session.wait_for_state(None).await;
    }
}
