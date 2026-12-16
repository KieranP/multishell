use multishell_test_support::scratch::scratch_dir;
use tokio::time::timeout;

use super::*;
use crate::SessionUpdate;
use crate::client::Client;
use crate::protocol::{LaunchCommand, SessionLaunch, TerminalRules, TerminalSize};

const PATIENCE: Duration = Duration::from_secs(10);
const LONG_IDLE: Duration = Duration::from_secs(600);

fn launch(home: &Path, script: &str) -> SessionLaunch {
    SessionLaunch {
        pane: uuid::Uuid::new_v4(),
        command: Some(LaunchCommand {
            program: "/bin/sh".into(),
            arguments: vec!["-c".to_owned(), script.to_owned()],
        }),
        tab_command: None,
        action_script: None,
        shell: None,
        directory: home.to_path_buf(),
        size: TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        },
        environment: vec![
            ("HOME".to_owned(), home.display().to_string()),
            ("HISTFILE".to_owned(), String::new()),
        ],
        agent: None,
        colors: None,
        rules: TerminalRules::default(),
    }
}

/// As `serve_host` sets it up, less the login shell, which a test never starts.
fn setup_for(folder: &BuildFolder, executable: &Path) -> DaemonSetup {
    DaemonSetup {
        socket: None,
        helper: Some(executable.to_path_buf()),
        integration_folder: Some(folder.integration()),
        drops_directory: Some(folder.0.join("drops")),
        finds_tools_through_login_shell: false,
    }
}

/// A build folder and a daemon serving it, as `multishell daemon` would.
struct Serving {
    scratch: tempfile::TempDir,
    folder: BuildFolder,
    served: tokio::task::JoinHandle<Result<(), HostDaemonError>>,
}

impl Serving {
    async fn start(idle_exit: Duration) -> Serving {
        let scratch = scratch_dir("host");
        let folder = BuildFolder(scratch.path().join("build"));
        let executable = folder.0.join("multishell");
        let served = {
            let folder = folder.clone();
            tokio::spawn(async move {
                serve_until_idle(&folder, &setup_for(&folder, &executable), idle_exit).await
            })
        };
        timeout(PATIENCE, async {
            while tokio::net::UnixStream::connect(folder.socket())
                .await
                .is_err()
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the daemon never listened");
        Serving {
            scratch,
            folder,
            served,
        }
    }

    async fn client(&self) -> Client {
        let stream = tokio::net::UnixStream::connect(self.folder.socket())
            .await
            .unwrap();
        Client::connect(stream).await.unwrap()
    }
}

async fn output_until(
    updates: &mut tokio::sync::mpsc::Receiver<SessionUpdate>,
    wanted: &str,
) -> String {
    let mut text = String::new();
    timeout(PATIENCE, async {
        while let Some(update) = updates.recv().await {
            if let SessionUpdate::Snapshot(bytes) | SessionUpdate::Output(bytes) = update {
                text.push_str(&String::from_utf8_lossy(&bytes));
                if text.contains(wanted) {
                    return;
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("never saw {wanted:?} in {text:?}"));
    text
}

#[tokio::test]
async fn a_session_outlives_the_connection_that_opened_it_and_a_later_one_attaches_to_it() {
    let serving = Serving::start(LONG_IDLE).await;
    let first = serving.client().await;
    let session = first
        .open_session(launch(
            serving.scratch.path(),
            "printf 'before\\n'; read line; printf 'after:%s\\n' \"$line\"; sleep 30",
        ))
        .await
        .unwrap();
    let mut attachment = first.attach(session).await.unwrap();
    output_until(&mut attachment.updates, "before").await;
    drop(attachment);
    drop(first);

    let second = serving.client().await;
    let mut reattached = second.attach(session).await.unwrap();
    output_until(&mut reattached.updates, "before").await;
    second.send_input(session, b"typed\r".to_vec()).unwrap();

    output_until(&mut reattached.updates, "after:typed").await;
}

#[tokio::test]
async fn a_daemon_with_no_app_and_no_running_program_ends_and_takes_its_socket_with_it() {
    let serving = Serving::start(Duration::from_millis(200)).await;
    let client = serving.client().await;
    let _exited = client
        .open_session(launch(serving.scratch.path(), "exit 0"))
        .await
        .unwrap();
    drop(client);

    let ended = timeout(PATIENCE, serving.served).await;

    assert!(matches!(ended, Ok(Ok(Ok(())))), "{ended:?}");
    assert!(!serving.folder.socket().exists());
}

#[tokio::test]
async fn a_running_program_keeps_the_daemon_up_with_no_app_connected() {
    let serving = Serving::start(Duration::from_millis(200)).await;
    let client = serving.client().await;
    let session = client
        .open_session(launch(serving.scratch.path(), "sleep 30"))
        .await
        .unwrap();
    drop(client);
    tokio::time::sleep(Duration::from_secs(1)).await;

    let later = serving.client().await;

    assert!(!serving.served.is_finished());
    assert!(later.close_session(session).await.is_ok());
}

#[tokio::test]
async fn a_second_daemon_for_the_same_build_is_refused() {
    let serving = Serving::start(LONG_IDLE).await;
    let executable = serving.folder.0.join("multishell");

    let setup = setup_for(&serving.folder, &executable);
    let second = serve_until_idle(&serving.folder, &setup, LONG_IDLE).await;

    assert!(
        matches!(second, Err(HostDaemonError::Socket(_))),
        "{second:?}"
    );
}

#[tokio::test]
async fn a_shutdown_request_ends_the_daemon_and_its_sessions() {
    let serving = Serving::start(LONG_IDLE).await;
    let client = serving.client().await;
    client
        .open_session(launch(serving.scratch.path(), "sleep 30"))
        .await
        .unwrap();

    client.shut_down().await.unwrap();

    let ended = timeout(PATIENCE, serving.served).await;
    assert!(matches!(ended, Ok(Ok(Ok(())))), "{ended:?}");
    assert!(!serving.folder.socket().exists());
}

#[test]
fn the_relay_passes_on_what_arrives_after_it_started_waiting_and_what_the_daemon_answers() {
    let (relay_end, mut daemon_end) = UnixStream::pair().unwrap();
    let (input_reader, input_writer) = std::io::pipe().unwrap();
    let (output_reader, output_writer) = std::io::pipe().unwrap();
    std::thread::spawn(move || {
        relay(
            relay_end,
            std::fs::File::from(OwnedFd::from(input_reader)),
            std::fs::File::from(OwnedFd::from(output_writer)),
        )
    });
    std::thread::sleep(Duration::from_millis(200));
    let (written, wrote) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut input = input_writer;
        let _ = written.send(input.write_all(b"hello"));
    });

    assert!(
        matches!(wrote.recv_timeout(PATIENCE), Ok(Ok(()))),
        "the write into the relay's input never finished"
    );
    daemon_end.set_read_timeout(Some(PATIENCE)).unwrap();
    let mut heard = [0; 5];
    std::io::Read::read_exact(&mut daemon_end, &mut heard).unwrap();
    assert_eq!(&heard, b"hello");
    daemon_end.write_all(b"answer").unwrap();
    let mut output = output_reader;
    let mut said = vec![0; STDIO_MARKER.len() + 6];
    std::io::Read::read_exact(&mut output, &mut said).unwrap();
    assert!(said.ends_with(b"answer"));
}

#[tokio::test]
async fn a_note_for_an_agent_is_written_in_the_hosts_own_drops_directory() {
    let serving = Serving::start(LONG_IDLE).await;
    let client = serving.client().await;

    let file = client
        .write_note("review-main.md".to_owned(), "# One\n".to_owned())
        .await
        .unwrap();

    assert!(file.starts_with(serving.folder.0.join("drops")));
    assert!(file.ends_with("review-main.md"));
    assert_eq!(std::fs::read_to_string(file).unwrap(), "# One\n");
}
