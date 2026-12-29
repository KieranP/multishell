//! What a daemon records for the debug tools while they are on. A program of its own, as every
//! daemon of a process records the same runs and reports.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

use std::path::Path;
use std::time::Duration;

use multishell_daemon::control::{ReportedState, SessionStateReport};
use multishell_daemon::test_support::launch_in;
use multishell_daemon::{
    Client, DaemonSetup, LaunchCommand, SessionLaunch, SessionProgram, connect_in_process,
};
use multishell_git::test_repository::repository;
use multishell_subprocess::run_recording::ProgramRun;
use multishell_test_support::scratch::scratch_dir;
use uuid::Uuid;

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
        runs: SessionProgram::Command(LaunchCommand {
            program: "/bin/cat".into(),
            arguments: Vec::new(),
        }),
        ..launch_in(home.path())
    };
    client.open_session(launch).await.unwrap();
    client.read_debug_counts().await.unwrap();

    for _ in 0..2 {
        let report = SessionStateReport {
            pane: Some(pane),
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
