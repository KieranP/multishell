//! What the helper does once nobody reads what it prints, as after `| head -1`.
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

use multishell_daemon::control::ControlReply;
use multishell_test_support::wait::poll_until;
use support::{CONTROL_SOCKET, Listener, PATIENCE, SIGPIPE, start_with_outputs};

fn unread() -> Stdio {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    writer.into()
}

fn ended_unread(line: &[&str], environment: &[(&str, &str)]) -> (ExitStatus, String) {
    let mut running = start_with_outputs(unread(), Stdio::piped(), line, environment);
    assert!(
        poll_until(PATIENCE, || running.child.try_wait().unwrap().is_some()),
        "{line:?}"
    );
    let mut said = String::new();
    let mut errors = running.child.stderr.take().unwrap();
    errors.read_to_string(&mut said).unwrap();
    (running.child.wait().unwrap(), said)
}

#[test]
fn what_the_helper_prints_itself_ends_it_quietly_by_the_signal_where_nobody_reads() {
    for line in [
        &["help"][..],
        &["tabs", "--help"],
        &["--version"],
        &["install-agent-hooks", "--agent", "codex", "--print"],
    ] {
        let (status, said) = ended_unread(line, &[]);

        assert_eq!(status.signal(), Some(SIGPIPE), "{line:?}: {status}, {said}");
        assert_eq!(said, "", "{line:?}");
    }
}

#[test]
fn what_the_app_answers_ends_it_quietly_by_the_signal_where_nobody_reads() {
    let app = Listener::new(Some(ControlReply::output("[]".to_owned())));
    let pane = "01234567-89ab-cdef-0123-456789abcdef";
    for line in [
        &["projects", "list"][..],
        &["panes", "read", pane, "--plain"],
        &["panes", "read", pane],
        &["panes", "wait", pane, "--text", "."],
    ] {
        let (status, said) = ended_unread(line, &[(CONTROL_SOCKET, &app.path_text())]);

        assert_eq!(status.signal(), Some(SIGPIPE), "{line:?}: {status}, {said}");
        assert_eq!(said, "", "{line:?}");
    }
}

#[test]
fn words_for_standard_error_end_it_by_the_signal_where_nobody_reads_them() {
    let mut running = start_with_outputs(Stdio::null(), unread(), &["frobnicate"], &[]);

    assert!(poll_until(PATIENCE, || {
        running.child.try_wait().unwrap().is_some()
    }));
    assert_eq!(running.child.wait().unwrap().signal(), Some(SIGPIPE));
}
