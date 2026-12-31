//! `multishell open` over a stand-in app: a script beside a copy of the helper,
//! which only records that it ran, so no test launches a real one.
#![allow(
    clippy::expect_used,
    clippy::let_underscore_must_use,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

mod support;

use std::io::Write;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_daemon::control::{ControlRefusal, ControlReply, ControlRequest};
use multishell_test_support::request_line::read_request_line;
use multishell_test_support::scratch::{ScratchSocket, copy_program, scratch_dir, write_script};
use multishell_test_support::wait::poll_until;
use support::{CONTROL_SOCKET, HELPER, Listener, PATIENCE, Run, run_helper_at};
use tempfile::TempDir;

struct Installed {
    root: TempDir,
    helper: PathBuf,
}

/// The helper copied to `helper`, and `stand_in` writing what it was given to
/// `started` then running `ending`.
fn installed(helper: &str, stand_in: &str, ending: &str) -> Installed {
    let root = scratch_dir("open");
    let helper = root.path().join(helper);
    std::fs::create_dir_all(helper.parent().unwrap()).unwrap();
    let started = root.path().join("started");
    let script = format!("printf '%s' \"$1\" > '{}'\n{ending}", started.display());
    copy_program(Path::new(HELPER), &helper).unwrap();
    write_script(&script, &root.path().join(stand_in)).unwrap();
    Installed { root, helper }
}

impl Installed {
    fn started(&self) -> PathBuf {
        self.root.path().join("started")
    }

    fn open(&self, socket: &Path) -> Run {
        let socket = socket.display().to_string();
        let opener = self.root.path().join("opener").display().to_string();
        let environment = [(CONTROL_SOCKET, &*socket), ("MULTISHELL_OPENER", &*opener)];
        run_helper_at(&self.helper, &["open"], &environment)
    }
}

/// An app that listens only once `started` is there, as one launched does.
fn answering_once_started(socket: &ScratchSocket, started: PathBuf) {
    let path = socket.path().to_path_buf();
    std::thread::spawn(move || {
        assert!(poll_until(PATIENCE, || started.exists()));
        let listener = UnixListener::bind(path).unwrap();
        for mut connection in listener.incoming().flatten() {
            read_request_line(&mut connection);
            let reply = ControlReply::done().encoded_line().unwrap();
            let _ = connection.write_all(reply.as_bytes());
        }
    });
}

#[test]
fn a_running_app_is_brought_forward_and_no_other_started() {
    let app = Listener::new(Some(ControlReply::done()));
    let installed = installed("multishell-cli", "Multishell", "");

    let output = installed.open(app.path());

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(app.requests(), [ControlRequest::BringForward {}]);
    assert!(!installed.started().exists());
}

#[test]
fn a_running_app_that_refuses_or_says_nothing_is_said_and_no_other_started() {
    let refusal = ControlReply::refused(ControlRefusal::AgentWorking {});
    for reply in [Some(refusal), None] {
        let app = Listener::new(reply);
        let installed = installed("multishell-cli", "Multishell", "");
        let output = installed.open(app.path());
        assert_eq!(output.status, 1);
        assert!(!output.standard_error.is_empty());
        assert!(!installed.started().exists());
    }
}

#[test]
fn the_app_beside_the_helper_is_started_and_open_returns_once_it_answers() {
    let socket = ScratchSocket::new("open");
    let installed = installed("multishell-cli", "Multishell", "");
    answering_once_started(&socket, installed.started());

    let output = installed.open(socket.path());

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(std::fs::read_to_string(installed.started()).unwrap(), "");
}

#[test]
fn a_helper_in_a_bundle_opens_that_bundle_through_the_system() {
    let socket = ScratchSocket::new("open");
    let installed = installed("X.app/Contents/Helpers/multishell", "opener", "");
    answering_once_started(&socket, installed.started());

    let output = installed.open(socket.path());

    assert!(output.succeeded(), "{}", output.standard_error);
    let opened = std::fs::read_to_string(installed.started()).unwrap();
    let bundle = installed.root.path().join("X.app");
    assert_eq!(Path::new(&opened), bundle);
}

#[test]
fn a_launch_that_fails_and_a_helper_with_no_app_are_said_at_once() {
    let nobody = ScratchSocket::new("open");
    let failing = installed("multishell-cli", "Multishell", "exit 3");
    let alone = installed("multishell-cli", "elsewhere", "");
    let began = std::time::Instant::now();

    let failed = failing.open(nobody.path());
    let none = alone.open(nobody.path());

    assert_eq!((failed.status, none.status), (1, 1));
    assert!(
        failed.standard_error.contains("could not open"),
        "{}",
        failed.standard_error
    );
    assert!(
        none.standard_error.contains("no app beside it"),
        "{}",
        none.standard_error
    );
    assert!(began.elapsed() < Duration::from_secs(20));
}
