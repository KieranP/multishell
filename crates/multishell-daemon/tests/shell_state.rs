//! A real zsh, bash and fish started with their integration through the
//! in-process daemon: what each reports of its title, directory and state.
#![allow(
    clippy::expect_used,
    clippy::let_underscore_must_use,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use multishell_core::shared::terminal::TerminalSize;
use multishell_daemon::test_support::{launch_in, open_and_attach, type_line, update_where};
use multishell_daemon::{
    Attachment, Client, DaemonSetup, SessionId, SessionLaunch, SessionState, SessionSummary,
    SessionUpdate, connect_in_process,
};
use multishell_test_support::scratch::scratch_dir;
use multishell_test_support::shells;
use tempfile::TempDir;
use tokio::time::timeout;

const PATIENCE: Duration = Duration::from_secs(15);
const BETWEEN_TRIES: Duration = Duration::from_secs(1);
/// fish 4 writes its own marks; an earlier one writes none.
const FIRST_FISH_WITH_MARKS: u32 = 4;

struct ShellSession {
    client: Client,
    session: SessionId,
    attachment: Attachment,
    summary: SessionSummary,
    shown: String,
    home: TempDir,
}

fn launch(shell: &Path, home: &Path) -> SessionLaunch {
    let mut launch = SessionLaunch {
        shell: Some(shell.to_owned()),
        ..launch_in(home)
    };
    launch
        .environment
        .push(("GHOSTTY_SHELL_FEATURES".to_owned(), "title".to_owned()));
    launch
}

impl ShellSession {
    async fn start(shell: &Path) -> ShellSession {
        let home = scratch_dir("shell-state");
        let client = connect_in_process(DaemonSetup::default()).await.unwrap();
        let (session, attachment) = open_and_attach(&client, launch(shell, home.path())).await;
        ShellSession {
            client,
            session,
            attachment,
            summary: SessionSummary::default(),
            shown: String::new(),
            home,
        }
    }

    async fn set_seen(&self, is_seen: bool) {
        self.client.set_seen(self.session, is_seen).await.unwrap();
    }

    /// The summaries the session sends, until one passes `wanted`.
    async fn wait_for(&mut self, what: &str, wanted: impl Fn(&SessionSummary) -> bool) {
        let waited = timeout(PATIENCE, async {
            while !wanted(&self.summary) {
                self.take_update().await;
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

    async fn take_update(&mut self) {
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
            Some(update @ (SessionUpdate::Snapshot(_) | SessionUpdate::Output(_))) => {
                self.shown.extend(update.text_for_tests());
            }
            None => panic!("the session's updates ended"),
        }
    }

    /// Typed again until it runs: a shell starting up can drop what was typed ahead of its prompt.
    async fn run_in_the_shell_starting(&mut self, line: &str, printed: &str) {
        let is_printed = |session: &ShellSession| session.shown.contains(printed);
        let waited = timeout(PATIENCE, async {
            while !is_printed(self) {
                type_line(&self.client, self.session, line);
                let answer = async {
                    while !is_printed(self) {
                        self.take_update().await;
                    }
                };
                let _ = timeout(BETWEEN_TRIES, answer).await;
            }
        })
        .await;
        assert!(
            waited.is_ok(),
            "{line:?} never ran after {}",
            self.shown_text()
        );
    }

    /// The summary once every request sent before has landed: a fresh attach sends it right after
    /// the snapshot, which the first attach's updates arrive ahead of.
    async fn summary_now(&mut self) -> SessionSummary {
        self.screen_now().await;
        match timeout(PATIENCE, self.attachment.updates.recv()).await {
            Ok(Some(SessionUpdate::Changed(summary))) => summary,
            other => panic!("an attach sent {other:?} after its snapshot"),
        }
    }

    /// What a fresh attach is sent of the screen.
    async fn screen_now(&mut self) -> String {
        self.attachment = self.client.attach(self.session).await.unwrap();
        update_where(
            &mut self.attachment.updates,
            "sent a snapshot",
            |update| match update {
                SessionUpdate::Snapshot(_) => Some(update.text_for_tests().into_iter().collect()),
                _ => None,
            },
        )
        .await
    }

    fn shown_text(&self) -> String {
        self.shown.escape_debug().to_string()
    }

    async fn wait_for_prompt(&mut self) {
        let home = self.home.path().to_owned();
        self.wait_for("reported its directory", |summary| {
            summary.directory.as_deref() == Some(&*home)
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
        type_line(&session.client, session.session, "false");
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
        type_line(&session.client, session.session, "sleep 1");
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
        type_line(&session.client, session.session, "sleep 1");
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
        type_line(&session.client, session.session, "cd deeper");
        session
            .wait_for("reported the cd", |summary| {
                summary.directory.as_deref() == Some(&*folder)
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
        type_line(&session.client, session.session, "false");
        session.wait_for_state(Some(SessionState::Failed)).await;
        session.client.clear_state(session.session).await.unwrap();
        session.wait_for_state(None).await;
    }
}

/// None is a line our bash or fish starts again with the integration.
const EXECS_OF_A_SHELL_WITHOUT_OURS: [&str; 2] = ["exec zsh -f", "exec bash --norc"];

async fn at_the_prompt_of_a_shell_without_ours(shell: &Path, exec: &str) -> ShellSession {
    let mut session = ShellSession::start(shell).await;
    session.wait_for_prompt().await;
    session.set_seen(true).await;
    session.wait_for_state(None).await;
    type_line(&session.client, session.session, exec);
    session
        .run_in_the_shell_starting("echo rea''dy", "ready")
        .await;
    session
}

#[tokio::test]
async fn a_shell_execed_without_our_integration_leaves_the_pane_no_state() {
    for shell in integrated_shells() {
        for exec in EXECS_OF_A_SHELL_WITHOUT_OURS {
            let mut session = at_the_prompt_of_a_shell_without_ours(&shell, exec).await;
            assert_eq!(
                session.summary_now().await.state,
                None,
                "{exec} in {shell:?}"
            );
        }
    }
}

#[tokio::test]
async fn a_resize_keeps_what_a_shell_execed_without_our_integration_printed() {
    for shell in integrated_shells() {
        for exec in EXECS_OF_A_SHELL_WITHOUT_OURS {
            let mut session = at_the_prompt_of_a_shell_without_ours(&shell, exec).await;
            let size = TerminalSize {
                columns: 60,
                ..launch_in(session.home.path()).size
            };
            session.client.resize(session.session, size).await.unwrap();
            let text = session.screen_now().await;
            assert!(text.contains("ready"), "{exec} in {shell:?}: {text:?}");
        }
    }
}
