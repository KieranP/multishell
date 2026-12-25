//! `open`, `info` and `quit`: the app as a whole.

use std::io;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use multishell_core::shared::system_words::system_words;
use multishell_daemon::control::{ControlRefusal, ControlRequest};
use multishell_daemon::helper_socket::send;
use multishell_daemon::{BroughtForward, app_bundle_around, bring_running_copy_forward};

use crate::Environment;
use crate::arguments::is_forced;
use crate::control::{
    ANSWER_TIMEOUT, AppAnswer, ask, ask_app, control_socket, no_answer_failure, refused,
};
use crate::outcome::{Failure, Outcome, UsageError};

/// How long `open` waits for the app to answer, and `quit` for it to go.
const APP_WAIT: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_millis(200);
/// The app's own name, in one folder with the helper outside a bundle.
const APP_FILE_NAME: &str = "Multishell";
const SYSTEM_OPENER: &str = "/usr/bin/open";
/// Names a stand-in for the system's opener, for the tests, which may not
/// launch an app; a debug build's alone, as the socket's is.
const OPENER_VARIABLE: &str = "MULTISHELL_OPENER";

/// The app a helper came with.
#[derive(Debug, PartialEq, Eq)]
enum OwnApp {
    /// A macOS `.app`, which Launch Services starts.
    Bundle(PathBuf),
    Executable(PathBuf),
}

impl OwnApp {
    /// Through any link to `helper`, as `/usr/local/bin/multishell` is one.
    fn of(helper: &Path) -> Option<OwnApp> {
        let helper = helper.canonicalize().ok()?;
        if let Some(bundle) = app_bundle_around(&helper) {
            return Some(OwnApp::Bundle(bundle.to_path_buf()));
        }
        let app = helper.with_file_name(APP_FILE_NAME);
        // A disk blind to case finds a helper named `multishell` by the app's name.
        let is_the_helper = app.metadata().ok()?.ino() == helper.metadata().ok()?.ino();
        (app.is_file() && !is_the_helper).then_some(OwnApp::Executable(app))
    }

    fn path(&self) -> &Path {
        match self {
            OwnApp::Bundle(path) | OwnApp::Executable(path) => path,
        }
    }

    /// Out of this terminal's process group, so Ctrl-C in it leaves the app up.
    fn start(&self, environment: &Environment) -> io::Result<Child> {
        let mut command = match self {
            OwnApp::Bundle(bundle) => {
                let mut opener = Command::new(opener(environment));
                opener.arg(bundle);
                opener
            }
            OwnApp::Executable(app) => Command::new(app),
        };
        command
            .current_dir("/")
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    }
}

fn opener(environment: &Environment) -> &str {
    environment
        .get(OPENER_VARIABLE)
        .filter(|_| cfg!(debug_assertions))
        .map_or(SYSTEM_OPENER, String::as_str)
}

/// This build's own app, brought forward or started, returning once it answers.
pub(super) fn run_open(arguments: &[String], environment: &Environment) -> Outcome {
    if !arguments.is_empty() {
        return Err(UsageError::new("open takes no arguments").into());
    }
    match bring_running_copy_forward(&control_socket(environment)?, APP_WAIT) {
        BroughtForward::Done => return Ok(()),
        BroughtForward::Refused(refusal) => return Err(refused(&refusal)),
        BroughtForward::NoAnswer => return Err(no_answer_failure()),
        BroughtForward::OutOfReach(error) => return Err(Failure::Said(error.to_string())),
        BroughtForward::NotRunning => {}
    }
    let app = std::env::current_exe()
        .ok()
        .and_then(|helper| OwnApp::of(&helper));
    let Some(app) = app else {
        let said = "this helper has no app beside it, so there is no app to open";
        return Err(Failure::Said(said.to_owned()));
    };
    start_and_wait(&app, environment, APP_WAIT)
}

/// Any answer but that no window is open yet is the app up.
fn start_and_wait(app: &OwnApp, environment: &Environment, wait: Duration) -> Outcome {
    let name = app.path().display();
    let mut started = app.start(environment).map_err(|error| {
        Failure::Said(format!("could not open {name}: {}", system_words(&error)))
    })?;
    let deadline = Instant::now() + wait;
    loop {
        if let Ok(Some(ended)) = started.try_wait()
            && !ended.success()
        {
            return Err(Failure::Said(format!("could not open {name}: {ended}")));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Failure::Said(format!(
                "{name} opened but did not answer within {} seconds",
                wait.as_secs()
            )));
        }
        let answer = ask_app(&ControlRequest::Info {}, environment, Some(remaining))?;
        if let AppAnswer::Replied(reply) = answer
            && reply.refusal != Some(ControlRefusal::NoWindow {})
        {
            return Ok(());
        }
        std::thread::sleep(POLL_INTERVAL.min(remaining));
    }
}

pub(super) fn run_info(arguments: &[String], environment: &Environment) -> Outcome {
    if !arguments.is_empty() {
        return Err(UsageError::new("info takes no arguments").into());
    }
    ask(&ControlRequest::Info {}, environment)
}

pub(super) fn run_quit(arguments: &[String], environment: &Environment) -> Outcome {
    let force = is_forced(arguments)?;
    quit(force, environment, APP_WAIT)
}

/// Returns once the socket is gone, the answer itself racing the exit. An app
/// that is not there has nothing to quit.
fn quit(force: bool, environment: &Environment, wait: Duration) -> Outcome {
    let request = ControlRequest::Quit { force };
    let reply = match ask_app(&request, environment, Some(ANSWER_TIMEOUT))? {
        AppAnswer::Replied(reply) => Some(reply),
        AppAnswer::ClosedSilently => None,
        AppAnswer::Failed(error) if error.is_nobody_listening() => return Ok(()),
        AppAnswer::Failed(error) if error.is_hang_up() => None,
        AppAnswer::Failed(error) => return Err(Failure::Said(error.to_string())),
    };
    if let Some(refusal) = reply.as_ref().and_then(|it| it.refusal.as_ref()) {
        return Err(refused(refusal));
    }
    let socket = control_socket(environment)?;
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline {
        if send("", &socket, None).is_err_and(|error| error.is_nobody_listening()) {
            return Ok(());
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    // No answer is a quit racing its reply, unless the app stays up.
    if reply.is_none() {
        return Err(no_answer_failure());
    }
    Err(Failure::Said("Multishell is still running".to_owned()))
}

#[cfg(test)]
mod tests {
    use std::fs::Permissions;
    use std::io::{Read, Write};
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::UnixListener;

    use multishell_test_support::scratch::{ScratchSocket, scratch_dir};

    use super::*;
    use crate::control::CONTROL_SOCKET_VARIABLE;

    #[test]
    fn a_helpers_app_is_its_bundle_or_the_one_beside_it_and_never_itself() {
        let scratch = scratch_dir("apps");
        let root = scratch.path();
        let file_in = |folder: &str, name: &str| {
            let folder = root.join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(name), name).unwrap();
            folder.join(name)
        };
        let bundled = file_in("X.app/Contents/Helpers", "multishell");
        let link = root.join("link");
        std::os::unix::fs::symlink(&bundled, &link).unwrap();
        let built = file_in("target", "multishell-cli");
        let app = file_in("target", "Multishell");
        let alone = file_in("alone", "multishell");

        let bundle = OwnApp::Bundle(root.join("X.app"));
        assert_eq!(OwnApp::of(&bundled).as_ref(), Some(&bundle));
        assert_eq!(OwnApp::of(&link), Some(bundle));
        assert_eq!(OwnApp::of(&built), Some(OwnApp::Executable(app)));
        assert_eq!(OwnApp::of(&alone), None);
    }

    /// Reads each request and closes without a word, as an older app does.
    fn app_answering_nothing(socket: &ScratchSocket) {
        let listener = UnixListener::bind(socket.path()).unwrap();
        std::thread::spawn(move || {
            for mut connection in listener.incoming().flatten() {
                let mut request = String::new();
                let _ = connection.read_to_string(&mut request);
                let _ = connection.flush();
            }
        });
    }

    fn environment_naming(socket: &ScratchSocket) -> Environment {
        Environment::from([(
            CONTROL_SOCKET_VARIABLE.to_owned(),
            socket.path().display().to_string(),
        )])
    }

    #[test]
    fn quitting_an_app_whose_socket_may_not_be_reached_fails_in_words() {
        if rustix::process::geteuid().is_root() {
            return;
        }
        let socket = ScratchSocket::new("quit-blocked");
        let _listener = UnixListener::bind(socket.path()).unwrap();
        std::fs::set_permissions(socket.path(), Permissions::from_mode(0o000)).unwrap();
        let environment = environment_naming(&socket);

        let failure = quit(false, &environment, Duration::from_millis(400)).unwrap_err();

        let Failure::Said(text) = failure else {
            panic!("{failure:?}");
        };
        assert!(text.contains("Permission denied"), "{text}");
    }

    #[test]
    fn quitting_an_app_that_answers_nothing_and_stays_up_says_it_may_be_older() {
        let socket = ScratchSocket::new("quit-silent");
        app_answering_nothing(&socket);
        let environment = environment_naming(&socket);

        let failure = quit(false, &environment, Duration::from_millis(400)).unwrap_err();

        let Failure::Said(text) = failure else {
            panic!("{failure:?}");
        };
        assert!(text.contains("older than this helper"), "{text}");
    }
}
