//! What a daemon records for the debug tools, from the first time an app asks
//! until it says they are off. In a program of its own, as every daemon of a
//! process records the same runs and reports.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use multishell_daemon::control::{ReportedState, SessionStateReport};
use multishell_daemon::{
    Client, DaemonSetup, LaunchCommand, ProgramRun, SessionLaunch, TerminalSize, connect_in_process,
};
use multishell_test_support::scratch::scratch_dir;
use uuid::Uuid;

fn repository() -> (tempfile::TempDir, PathBuf) {
    let scratch = scratch_dir("debug-counts");
    let made = Command::new("git")
        .args(["init", "-q"])
        .current_dir(scratch.path())
        .status()
        .unwrap();
    assert!(made.success());
    let top = scratch.path().canonicalize().unwrap();
    (scratch, top)
}

async fn runs_in(client: &Client, folder: &Path) -> Vec<ProgramRun> {
    let mut runs = client.read_debug_counts().await.unwrap().work.finished_runs;
    runs.retain(|run| Path::new(&run.directory) == folder);
    runs
}

#[tokio::test]
async fn each_git_run_is_told_once_with_what_it_used_from_the_first_read_to_the_end() {
    let (_scratch, top) = repository();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();

    client.list_worktrees(top.clone()).await.unwrap();
    assert!(runs_in(&client, &top).await.is_empty());

    client.list_worktrees(top.clone()).await.unwrap();
    let runs = runs_in(&client, &top).await;
    let listing = runs
        .iter()
        .find(|run| run.command.starts_with("git worktree list"))
        .unwrap();
    assert!(listing.duration > Duration::ZERO);
    let usage = listing.exit_usage.unwrap();
    assert!(usage.cpu_time < Duration::from_secs(60), "{usage:?}");
    if cfg!(target_os = "macos") {
        assert!(usage.cpu_time > Duration::ZERO, "{usage:?}");
        assert!(usage.peak_footprint.unwrap() > 100_000, "{usage:?}");
    } else {
        let peak = usage.peak_footprint;
        assert!(peak.is_none_or(|peak| peak > 100_000), "{usage:?}");
    }
    assert!(runs_in(&client, &top).await.is_empty());

    client.end_debug_counts();
    client.list_worktrees(top.clone()).await.unwrap();
    assert!(runs_in(&client, &top).await.is_empty());
}

#[tokio::test]
async fn each_state_report_handled_is_counted_and_timed() {
    let home = scratch_dir("debug-counts-home");
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let pane = Uuid::new_v4();
    let launch = SessionLaunch {
        pane,
        command: Some(LaunchCommand {
            program: "/bin/cat".into(),
            arguments: Vec::new(),
        }),
        tab_command: None,
        action_script: None,
        shell: None,
        directory: home.path().to_owned(),
        size: TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        },
        environment: vec![("HISTFILE".to_owned(), String::new())],
        agent: None,
        colors: None,
        rules: Default::default(),
    };
    client.open_session(launch).await.unwrap();
    client.read_debug_counts().await.unwrap();

    for _ in 0..2 {
        let report = SessionStateReport {
            session: Some(pane),
            ..SessionStateReport::new(ReportedState::Running)
        };
        client.report(report).await.unwrap();
    }
    let mut counted = 0;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while counted < 2 && tokio::time::Instant::now() < deadline {
        let reports = client.read_debug_counts().await.unwrap().work.state_reports;
        assert!(reports.slowest_duration <= reports.total_duration);
        counted += reports.count;
    }
    assert_eq!(counted, 2);
}
