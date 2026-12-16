//! The built `multishell` run as a hook or a person runs it, and stand-ins
//! for the app that record what reaches them.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use multishell_daemon::control::{ControlReply, ControlRequest};
use multishell_daemon::helper_socket::send;
use multishell_test_support::scratch::{ScratchSocket, scratch_dir};
use multishell_test_support::wait::poll_until;
use tempfile::TempDir;

pub const PATIENCE: Duration = Duration::from_secs(10);
const BARRIER: &str = "barrier";
pub const HELPER: &str = env!("CARGO_BIN_EXE_multishell-cli");

/// What the helper printed and how it exited.
pub struct Run {
    pub status: i32,
    pub standard_output: String,
    pub standard_error: String,
}

impl Run {
    pub fn succeeded(&self) -> bool {
        self.status == 0
    }
}

/// With a scratch home and no socket of a real app reachable: a variable a
/// test does not set names nothing that is listening.
fn helper_command(arguments: &[&str], environment: &[(&str, &str)], home: &TempDir) -> Command {
    command_of(Path::new(HELPER), arguments, environment, home)
}

fn command_of(
    helper: &Path,
    arguments: &[&str],
    environment: &[(&str, &str)],
    home: &TempDir,
) -> Command {
    let nobody = home.path().join("nobody.sock");
    let mut command = Command::new(helper);
    command
        .args(arguments)
        .env_clear()
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", home.path())
        .env("HISTFILE", "")
        .env("MULTISHELL_CONTROL_SOCKET", &nobody)
        .env("MULTISHELL_SOCKET", &nobody)
        .envs(environment.iter().copied());
    command
}

pub fn run(arguments: &[&str], environment: &[(&str, &str)]) -> Run {
    run_helper_at(Path::new(HELPER), arguments, environment)
}

/// As `run`, for a copy of the helper a test put somewhere.
pub fn run_helper_at(helper: &Path, arguments: &[&str], environment: &[(&str, &str)]) -> Run {
    let home: TempDir = scratch_dir("helper-home");
    let output: Output = command_of(helper, arguments, environment, &home)
        .stdin(Stdio::null())
        .output()
        .expect("the helper runs");
    Run {
        status: output.status.code().unwrap_or(-1),
        standard_output: String::from_utf8_lossy(&output.stdout).into_owned(),
        standard_error: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// As a hook runs it: `input` on its stdin, then closed.
pub fn run_with_input(arguments: &[&str], environment: &[(&str, &str)], input: &str) -> Run {
    let home: TempDir = scratch_dir("helper-home");
    let mut child = helper_command(arguments, environment, &home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the helper starts");
    let mut stdin = child.stdin.take().expect("piped");
    let _ = stdin.write_all(input.as_bytes());
    drop(stdin);
    let output = child.wait_with_output().expect("the helper ends");
    Run {
        status: output.status.code().unwrap_or(-1),
        standard_output: String::from_utf8_lossy(&output.stdout).into_owned(),
        standard_error: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// The helper still running, its input a pipe the test writes to.
pub struct Running {
    pub child: Child,
    _home: TempDir,
}

pub fn start(arguments: &[&str], environment: &[(&str, &str)]) -> Running {
    start_printing_to(Stdio::null, arguments, environment)
}

/// As `start`, with both of its outputs made by `output`.
pub fn start_printing_to(
    output: fn() -> Stdio,
    arguments: &[&str],
    environment: &[(&str, &str)],
) -> Running {
    start_with_outputs(output(), output(), arguments, environment)
}

pub fn start_with_outputs(
    standard_output: Stdio,
    standard_error: Stdio,
    arguments: &[&str],
    environment: &[(&str, &str)],
) -> Running {
    let home: TempDir = scratch_dir("helper-home");
    let child = helper_command(arguments, environment, &home)
        .stdin(Stdio::piped())
        .stdout(standard_output)
        .stderr(standard_error)
        .spawn()
        .expect("the helper starts");
    Running { child, _home: home }
}

/// A socket that records each line written to it and answers each with
/// `reply`: none closes without a word, as an older app does.
pub struct Listener {
    socket: ScratchSocket,
    received: Arc<Mutex<Vec<String>>>,
}

impl Listener {
    pub fn new(reply: Option<ControlReply>) -> Listener {
        Listener::answering(reply.into_iter().collect())
    }

    /// Answers each line with the next of `replies`, the last again and
    /// again; none closes without a word.
    pub fn answering(replies: Vec<ControlReply>) -> Listener {
        let socket = ScratchSocket::new("helper");
        let listener = UnixListener::bind(socket.path()).unwrap();
        let received = Arc::new(Mutex::new(Vec::new()));
        let recorder = received.clone();
        let answers: Vec<String> = replies
            .iter()
            .map(|reply| reply.encoded_line().unwrap())
            .collect();
        std::thread::spawn(move || {
            for (index, mut connection) in listener.incoming().flatten().enumerate() {
                let mut text = String::new();
                let _ = connection.read_to_string(&mut text);
                if !text.trim().is_empty() {
                    recorder
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(text.trim().to_owned());
                }
                if let Some(answer) = answers.get(index).or(answers.last()) {
                    let _ = connection.write_all(answer.as_bytes());
                }
            }
        });
        Listener { socket, received }
    }

    pub fn path(&self) -> &Path {
        self.socket.path()
    }

    pub fn path_text(&self) -> String {
        self.socket.path().display().to_string()
    }

    pub fn lines(&self) -> Vec<String> {
        self.received
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn requests(&self) -> Vec<ControlRequest> {
        self.lines()
            .iter()
            .map(|line| ControlRequest::parse(line).expect("a request"))
            .collect()
    }

    pub fn wait_for_lines(&self, count: usize) -> Vec<String> {
        assert!(
            poll_until(PATIENCE, || self.lines().len() >= count),
            "{:?}",
            self.lines()
        );
        self.lines()
    }

    /// Every line that arrived before a barrier written after them.
    pub fn lines_up_to_a_barrier(&self) -> Vec<String> {
        send(&format!("{BARRIER}\n"), self.path(), Some(PATIENCE)).unwrap();
        assert!(poll_until(PATIENCE, || self
            .lines()
            .contains(&BARRIER.to_owned())));
        self.lines()
            .into_iter()
            .take_while(|line| line != BARRIER)
            .collect()
    }
}
