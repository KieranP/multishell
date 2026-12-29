//! `debug samples --follow` and `debug log --follow` against a stand-in app: what
//! is printed as it lands, and each way following ends.
#![allow(
    clippy::expect_used,
    clippy::let_underscore_must_use,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

mod support;

use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};

use multishell_daemon::control::{ControlRefusal, ControlReply, ControlRequest};
use multishell_test_support::wait::poll_until;
use uuid::Uuid;

use support::{
    CONTROL_SOCKET, Listener, PATIENCE, Running, SIGPIPE, run, start_printing_to,
    start_with_outputs,
};

fn numbered(sequences: std::ops::Range<usize>) -> ControlReply {
    let samples: Vec<String> = sequences
        .map(|sequence| format!(r#"{{"appMemory":7,"sequence":{sequence}}}"#))
        .collect();
    ControlReply::output(format!("[{}]", samples.join(",")))
}

fn from_run(run: u128, reply: ControlReply) -> ControlReply {
    ControlReply {
        run: Some(Uuid::from_u128(run)),
        ..reply
    }
}

fn lines(sequences: std::ops::Range<usize>) -> String {
    sequences
        .map(|sequence| format!("{{\"appMemory\":7,\"sequence\":{sequence}}}\n"))
        .collect()
}

fn following(app: &Listener, line: &[&str]) -> Running {
    start_printing_to(Stdio::piped, line, &[(CONTROL_SOCKET, &app.path_text())])
}

fn ended(running: &mut Running) -> ExitStatus {
    assert!(poll_until(PATIENCE, || {
        running.child.try_wait().unwrap().is_some()
    }));
    running.child.wait().unwrap()
}

#[test]
fn each_new_sample_is_printed_once_on_a_line_of_its_own_up_to_the_count() {
    let app = Listener::answering(vec![numbered(0..1), numbered(0..2), numbered(1..5)]);
    let started = Instant::now();

    let output = run(
        &["debug", "samples", "--follow", "--count", "3"],
        &[(CONTROL_SOCKET, &app.path_text())],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(output.standard_output, lines(1..4));
    assert_eq!(app.lines().len(), 3);
    assert!(started.elapsed() >= Duration::from_secs(2));
}

#[test]
fn the_last_ones_asked_for_come_first_and_are_not_counted() {
    let app = Listener::answering(vec![numbered(3..5), numbered(4..6)]);

    let output = run(
        &[
            "debug", "samples", "--follow", "--last", "2", "--count", "1",
        ],
        &[(CONTROL_SOCKET, &app.path_text())],
    );

    assert_eq!(output.standard_output, lines(3..6));
    assert_eq!(app.requests()[0], ControlRequest::DebugSamples { last: 2 });
}

#[test]
fn an_app_started_again_between_two_looks_has_its_samples_printed_from_its_first() {
    let app = Listener::answering(vec![
        from_run(1, numbered(7..9)),
        from_run(2, numbered(0..1)),
        from_run(2, numbered(0..3)),
        ControlReply::refused(ControlRefusal::DebugToolsOff {}),
    ]);

    let output = run(
        &["debug", "samples", "--follow"],
        &[(CONTROL_SOCKET, &app.path_text())],
    );

    assert_eq!(output.standard_output, lines(0..3));
}

#[test]
fn an_app_started_again_with_more_samples_than_were_read_has_every_one_printed() {
    let app = Listener::answering(vec![
        from_run(1, numbered(0..1)),
        from_run(2, numbered(0..4)),
        ControlReply::refused(ControlRefusal::DebugToolsOff {}),
    ]);

    let output = run(
        &["debug", "samples", "--follow"],
        &[(CONTROL_SOCKET, &app.path_text())],
    );

    assert_eq!(output.standard_output, lines(0..4));
}

#[test]
fn an_app_started_again_with_more_log_lines_than_were_read_has_every_one_printed() {
    let app = Listener::answering(vec![
        from_run(1, numbered(0..2)),
        from_run(1, numbered(0..3)),
        from_run(2, numbered(0..5)),
        ControlReply::refused(ControlRefusal::DebugToolsOff {}),
    ]);

    let output = run(
        &["debug", "log", "--follow"],
        &[(CONTROL_SOCKET, &app.path_text())],
    );

    assert_eq!(output.standard_output, lines(2..3) + &lines(0..5));
}

#[test]
fn a_followed_log_starts_after_what_was_logged_before_and_prints_words_alone_if_plain() {
    let line = |sequence: usize, words: &str| {
        format!(r#"{{"sequence":{sequence},"timestamp":"T{sequence}","eventMessage":"{words}"}}"#)
    };
    let told = |lines: &[String]| ControlReply::output(format!("[{}]", lines.join(",")));
    let app = Listener::answering(vec![
        told(&[line(0, "same")]),
        told(&[line(0, "same"), line(1, "same"), line(2, "other")]),
        ControlReply::refused(ControlRefusal::DebugToolsOff {}),
    ]);

    let output = run(
        &["debug", "log", "--follow", "--plain"],
        &[(CONTROL_SOCKET, &app.path_text())],
    );

    assert_eq!(output.standard_output, "T1 same\nT2 other\n");
    assert_eq!(output.status, 1);
}

#[test]
fn an_app_that_quits_ends_the_following_saying_it_cannot_be_reached() {
    let app = Listener::new(Some(numbered(0..1)));
    let mut running = following(&app, &["debug", "samples", "--follow"]);
    app.wait_for_lines(1);
    drop(app);

    assert_eq!(ended(&mut running).code(), Some(1));
    let mut said = String::new();
    let errors = running.child.stderr.as_mut().unwrap();
    errors.read_to_string(&mut said).unwrap();
    assert!(said.contains("could not reach Multishell"), "{said}");
}

#[test]
fn a_reader_that_goes_ends_the_following_with_nothing_new_to_print() {
    let app = Listener::new(Some(ControlReply::output("[]".to_owned())));
    let mut running = following(&app, &["debug", "log", "--follow"]);
    app.wait_for_lines(2);
    drop(running.child.stdout.take());

    assert_eq!(ended(&mut running).signal(), Some(SIGPIPE));
}

#[test]
fn a_reader_gone_before_the_last_samples_asked_for_are_printed_ends_the_following() {
    let app = Listener::new(Some(numbered(0..2)));
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);

    let mut running = start_with_outputs(
        writer.into(),
        Stdio::null(),
        &["debug", "samples", "--follow", "--last", "2"],
        &[(CONTROL_SOCKET, &app.path_text())],
    );

    assert_eq!(ended(&mut running).signal(), Some(SIGPIPE));
    assert_eq!(app.lines().len(), 1);
}

#[test]
fn an_interrupt_ends_the_following_at_once() {
    let app = Listener::new(Some(numbered(0..1)));
    let mut running = following(&app, &["debug", "samples", "--follow"]);
    app.wait_for_lines(1);
    let pid = rustix::process::Pid::from_child(&running.child);
    rustix::process::kill_process(pid, rustix::process::Signal::INT).unwrap();

    assert_eq!(ended(&mut running).signal(), Some(2));
}
