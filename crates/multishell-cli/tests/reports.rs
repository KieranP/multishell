//! The built `multishell` reporting as hooks and shells run it.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod support;

use multishell_daemon::control::{ReportedState, SessionStateReport, WorkerPhase, WorkerReport};
use std::io::Write;
use std::process::{Command, Stdio};

use multishell_test_support::wait::poll_until;
use support::{Listener, PATIENCE, run, start};
use uuid::Uuid;

fn report(line: &str) -> SessionStateReport {
    SessionStateReport::parse(line).expect("a report")
}

#[test]
fn state_reaches_the_server_with_the_session_from_the_environment() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let session = Uuid::new_v4();
    let pane = session.to_string().to_uppercase();

    let output = run(
        &["state", "running", "--pid", "4242"],
        &[
            ("MULTISHELL_SOCKET", &socket),
            ("MULTISHELL_PANE_ID", &pane),
            ("MULTISHELL_WORKTREE_PATH", "/w/repo"),
        ],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    let sent = report(&listener.wait_for_lines(1)[0]);
    assert_eq!(sent.state, ReportedState::Running);
    assert_eq!(sent.session, Some(session));
    assert_eq!(sent.working_directory.as_deref(), Some("/w/repo"));
    assert_eq!(sent.pid, Some(4242));
    assert_eq!(sent.version, 1);
}

#[test]
fn every_option_the_integrations_pass_reaches_the_report() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let session = Uuid::new_v4().to_string();

    let output = run(
        &[
            "state",
            "error",
            "--session",
            &session,
            "--cwd",
            "/w/repo",
            "--pid",
            "4242",
            "--message",
            "build failed",
            "--agent",
            "opencode",
            "--shell",
            "true",
            "--new-turn",
            "true",
        ],
        &[("MULTISHELL_SOCKET", &socket)],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    let sent = report(&listener.wait_for_lines(1)[0]);
    assert_eq!(sent.state, ReportedState::Error);
    assert_eq!(sent.session.map(|it| it.to_string()), Some(session));
    assert_eq!(sent.working_directory.as_deref(), Some("/w/repo"));
    assert_eq!(sent.pid, Some(4242));
    assert_eq!(sent.message.as_deref(), Some("build failed"));
    assert_eq!(sent.agent_id.as_deref(), Some("opencode"));
    assert_eq!(sent.is_from_shell_integration, Some(true));
    assert_eq!(sent.starts_turn, Some(true));
}

#[test]
fn state_can_say_the_agent_resumes_and_that_an_end_wakes_no_turn() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let environment = [("MULTISHELL_SOCKET", socket.as_str())];

    let stop = run(
        &["state", "done", "--agent", "opencode", "--resumes", "true"],
        &environment,
    );
    assert!(stop.succeeded(), "{}", stop.standard_error);
    let end = run(
        &[
            "state",
            "running",
            "--agent",
            "opencode",
            "--subagent",
            "ses_1",
            "--subagent-phase",
            "ended",
            "--subagent-wakes",
            "false",
        ],
        &environment,
    );
    assert!(end.succeeded(), "{}", end.standard_error);
    let orphan = run(
        &["state", "running", "--subagent-wakes", "false"],
        &environment,
    );
    assert_eq!(orphan.status, 2);
    assert!(orphan.standard_error.contains("--subagent-wakes"));

    let lines = listener.lines_up_to_a_barrier();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(report(&lines[0]).resumes_after_workers, Some(true));
    let mut ended = WorkerReport::new("ses_1", WorkerPhase::Ended);
    ended.wakes_agent = Some(false);
    assert_eq!(report(&lines[1]).worker, Some(ended));
}

#[test]
fn state_can_list_what_is_still_out_including_nothing() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    for out in ["ses_1,ses_2", ""] {
        let stop = run(
            &["state", "done", "--agent", "opencode", "--out", out],
            &[("MULTISHELL_SOCKET", &socket)],
        );
        assert!(stop.succeeded(), "{}", stop.standard_error);
    }

    let lines = listener.wait_for_lines(2);
    let out = |line: &str| {
        report(line)
            .workers_out
            .map(|workers| workers.into_iter().map(|it| it.id).collect::<Vec<_>>())
    };
    assert_eq!(
        out(&lines[0]),
        Some(vec!["ses_1".to_owned(), "ses_2".to_owned()])
    );
    assert_eq!(out(&lines[1]), Some(vec![]));
}

#[test]
fn a_stop_listing_more_workers_than_a_line_holds_still_arrives_without_the_list() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let ids: Vec<String> = (0..1000)
        .map(|_| format!("{}{}{}", Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()))
        .collect();

    let stop = run(
        &[
            "state",
            "done",
            "--agent",
            "opencode",
            "--out",
            &ids.join(","),
        ],
        &[("MULTISHELL_SOCKET", &socket)],
    );

    assert!(stop.succeeded(), "{}", stop.standard_error);
    let sent = report(&listener.wait_for_lines(1)[0]);
    assert_eq!(sent.state, ReportedState::Done);
    assert_eq!(sent.workers_out, None);
}

#[test]
fn state_names_a_worker_only_with_its_id_and_phase_together() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let environment = [("MULTISHELL_SOCKET", socket.as_str())];

    let output = run(
        &[
            "state",
            "running",
            "--agent",
            "opencode",
            "--subagent",
            "ses_1",
            "--subagent-phase",
            "working",
            "--subagent-type",
            "explore",
            "--subagent-parent",
            "ses_0",
        ],
        &environment,
    );
    assert!(output.succeeded(), "{}", output.standard_error);

    let half_said = run(&["state", "running", "--subagent", "ses_1"], &environment);
    assert_eq!(half_said.status, 2);
    assert!(half_said.standard_error.contains("--subagent-phase"));
    let phase_alone = run(
        &["state", "running", "--subagent-phase", "ended"],
        &environment,
    );
    assert_eq!(phase_alone.status, 2);
    let type_alone = run(
        &["state", "running", "--subagent-type", "explore"],
        &environment,
    );
    assert_eq!(type_alone.status, 2);
    assert!(type_alone.standard_error.contains("--subagent"));
    let parent_alone = run(
        &["state", "running", "--subagent-parent", "ses_0"],
        &environment,
    );
    assert!(
        parent_alone
            .standard_error
            .contains("--subagent-parent needs --subagent")
    );

    let lines = listener.lines_up_to_a_barrier();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let mut working = WorkerReport::new("ses_1", WorkerPhase::Working);
    working.kind = Some("explore".to_owned());
    working.parent_id = Some("ses_0".to_owned());
    assert_eq!(report(&lines[0]).worker, Some(working));
}

#[test]
fn a_state_without_a_pid_names_the_nearest_ancestor_that_is_not_a_shell() {
    let listener = Listener::new(None);
    let socket = listener.path_text();

    let output = run(&["state", "running"], &[("MULTISHELL_SOCKET", &socket)]);

    assert!(output.succeeded(), "{}", output.standard_error);
    let sent = report(&listener.wait_for_lines(1)[0]);
    assert_eq!(sent.pid, Some(std::process::id() as i32));
}

#[test]
fn state_with_nobody_listening_fails_loudly() {
    let output = run(&["state", "done"], &[]);

    assert_eq!(output.status, 1);
    assert!(output.standard_error.contains("could not reach Multishell"));
}

#[test]
fn a_pid_that_is_no_number_is_a_usage_error_that_reports_nothing() {
    let listener = Listener::new(None);
    let socket = listener.path_text();

    let output = run(
        &["state", "done", "--pid", "abc"],
        &[("MULTISHELL_SOCKET", &socket)],
    );

    assert_eq!(output.status, 2);
    assert!(listener.lines_up_to_a_barrier().is_empty());
}

#[test]
fn command_started_and_finished_map_to_running_done_and_failed() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let session = Uuid::new_v4();
    let pane = session.to_string();
    let environment = [
        ("MULTISHELL_SOCKET", socket.as_str()),
        ("MULTISHELL_PANE_ID", pane.as_str()),
        ("MULTISHELL_WORKTREE_PATH", "/w/repo"),
    ];

    for line in [
        &["command-started", "--pid", "4242"][..],
        &["command-finished", "--exit", "0", "--duration", "3.5"],
        &["command-finished", "--exit", "2"],
        &["command-finished", "--exit", "130"],
    ] {
        assert!(run(line, &environment).succeeded(), "{line:?}");
        listener.lines_up_to_a_barrier();
    }

    let reports: Vec<SessionStateReport> = listener
        .lines()
        .iter()
        .filter(|line| *line != "barrier")
        .map(|line| report(line))
        .collect();
    let states: Vec<ReportedState> = reports.iter().map(|it| it.state).collect();
    assert_eq!(
        states,
        [
            ReportedState::Running,
            ReportedState::Done,
            ReportedState::Error,
            ReportedState::Done
        ],
        "signals are not failures"
    );
    assert_eq!(reports[1].duration, Some(3.5));
    assert_eq!(reports[2].duration, None);
    assert_eq!(reports[0].session, Some(session));
    assert_eq!(reports[0].working_directory.as_deref(), Some("/w/repo"));
    assert_eq!(reports[0].pid, Some(4242), "the shell's pid");
    assert!(
        reports
            .iter()
            .all(|it| it.is_from_shell_integration == Some(true)),
        "both are the shell's own, which is what may take an agent's mark back"
    );

    assert!(run(&["state", "running"], &environment).succeeded());
    let last = listener.wait_for_lines(9).pop().unwrap();
    assert_eq!(
        report(&last).is_from_shell_integration,
        None,
        "and a script of the user's is not, whatever state it reports"
    );
}

#[test]
fn a_missing_exit_or_a_number_that_is_none_is_a_usage_error_that_reports_nothing() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let pane = Uuid::new_v4().to_string();
    let environment = [
        ("MULTISHELL_SOCKET", socket.as_str()),
        ("MULTISHELL_PANE_ID", pane.as_str()),
    ];

    for line in [
        &["command-finished"][..],
        &["command-finished", "--exit", "1x"],
        &["command-finished", "--exit", "0", "--duration", "soon"],
        &["command-started", "--pid", "abc"],
    ] {
        assert_eq!(run(line, &environment).status, 2, "{line:?}");
    }

    assert!(listener.lines_up_to_a_barrier().is_empty());
}

#[test]
fn a_relay_reports_each_line_it_reads_until_its_input_closes_and_drops_the_rest() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let mut relay = start(&["relay"], &[("MULTISHELL_SOCKET", &socket)]);

    let mut input = relay.child.stdin.take().unwrap();
    input
        .write_all(
            b"command-started 4242 make\nnonsense\ncommand-started 1 two words\n\
              command-finished 1 2.5\n",
        )
        .unwrap();
    drop(input);
    let status = relay.child.wait().unwrap();

    assert!(status.success());
    let sent: Vec<SessionStateReport> = listener
        .lines_up_to_a_barrier()
        .iter()
        .map(|line| report(line))
        .collect();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(sent[0].state, ReportedState::Running);
    assert_eq!(sent[0].pid, Some(4242));
    assert_eq!(sent[0].command.as_deref(), Some("make"));
    assert_eq!(sent[1].state, ReportedState::Error);
    assert_eq!(sent[1].duration, Some(2.5));
}

#[test]
fn a_relay_reports_every_line_of_a_burst_while_its_shell_lives_and_its_input_stays_open() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let mut shell = Command::new("/bin/sleep")
        .arg("60")
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let pid = shell.id().to_string();
    let finishes = 50;
    let mut burst = format!("{}\n", "x".repeat(4000));
    burst.push_str(&"command-finished 0 1\n".repeat(finishes));
    let mut relay = start(&["relay", "--pid", &pid], &[("MULTISHELL_SOCKET", &socket)]);
    let mut input = relay.child.stdin.take().unwrap();

    input.write_all(burst.as_bytes()).unwrap();
    let all_arrived = poll_until(PATIENCE, || listener.lines().len() >= finishes);

    let arrived = listener.lines().len();
    shell.kill().unwrap();
    shell.wait().unwrap();
    drop(input);
    let _ = relay.child.wait();
    assert!(all_arrived, "{arrived} of {finishes}");
}

#[test]
fn a_relay_ends_with_its_shell_though_a_child_holds_its_input_open() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let mut shell = Command::new("/bin/sleep")
        .arg("60")
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let pid = shell.id().to_string();
    let mut relay = start(&["relay", "--pid", &pid], &[("MULTISHELL_SOCKET", &socket)]);
    let mut input = relay.child.stdin.take().unwrap();
    input.write_all(b"command-finished 0 1\n").unwrap();

    shell.kill().unwrap();
    shell.wait().unwrap();

    assert!(
        poll_until(PATIENCE, || relay.child.try_wait().unwrap().is_some()),
        "the relay outlived its shell"
    );
    let sent = listener.wait_for_lines(1);
    assert_eq!(report(&sent[0]).state, ReportedState::Done);
    drop(input);
}
